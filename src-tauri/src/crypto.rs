//! The vault file: `RAM2` + mode byte + payload.
//! Mode 0 is Windows DPAPI (tied to the Windows user); mode 1 is salt + nonce + XChaCha20-Poly1305 under an Argon2id key.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

use crate::error::{Error, Result};

const MAGIC: &[u8; 4] = b"RAM2";
const SALT: usize = 16;
const NONCE: usize = 24;

#[derive(Clone)]
pub enum Key {
    Windows,
    Password { salt: [u8; SALT], key: Zeroizing<[u8; 32]> },
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|e| Error::with("internal", e))?;
    Ok(b)
}

fn derive(password: &str, salt: [u8; SALT]) -> Result<Key> {
    let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|e| Error::with("internal", e))?;
    let mut key = Zeroizing::new([0; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), &salt, &mut *key)
        .map_err(|e| Error::with("internal", e))?;
    Ok(Key::Password { salt, key })
}

impl Key {
    pub fn from_password(password: &str) -> Result<Key> {
        derive(password, random()?)
    }

    pub fn seal(&self, plain: &[u8]) -> Result<Vec<u8>> {
        let mut out = MAGIC.to_vec();
        match self {
            Key::Windows => {
                out.push(0);
                out.extend(dpapi::protect(plain, None)?);
            }
            Key::Password { salt, key } => {
                let nonce: [u8; NONCE] = random()?;
                let sealed = XChaCha20Poly1305::new((&**key).into())
                    .encrypt(XNonce::from_slice(&nonce), plain)
                    .map_err(|_| Error::new("internal"))?;
                out.push(1);
                out.extend(salt);
                out.extend(nonce);
                out.extend(sealed);
            }
        }
        Ok(out)
    }
}

pub fn needs_password(file: &[u8]) -> bool {
    file.starts_with(MAGIC) && file.get(4) == Some(&1)
}

pub fn open(file: &[u8], password: Option<&str>) -> Result<(Key, Zeroizing<Vec<u8>>)> {
    let damaged = || Error::new("vaultDamaged");
    let body = file.strip_prefix(MAGIC).ok_or_else(damaged)?;
    match body.split_first() {
        Some((0, sealed)) => Ok((Key::Windows, Zeroizing::new(dpapi::unprotect(sealed, None).map_err(|_| Error::new("vaultOtherUser"))?))),
        Some((1, rest)) if rest.len() > SALT + NONCE => {
            let password = password.ok_or(Error::new("needsPassword"))?;
            let (salt, rest) = rest.split_at(SALT);
            let (nonce, sealed) = rest.split_at(NONCE);
            let key = derive(password, salt.try_into().map_err(|_| damaged())?)?;
            let Key::Password { key: raw, .. } = &key else { return Err(damaged()) };
            let plain = XChaCha20Poly1305::new((&**raw).into())
                .decrypt(XNonce::from_slice(nonce), sealed)
                .map_err(|_| Error::new("wrongPassword"))?;
            Ok((key, Zeroizing::new(plain)))
        }
        _ => Err(damaged()),
    }
}

#[cfg(windows)]
pub mod dpapi {
    use crate::error::{Error, Result};
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
    use windows::core::PCWSTR;

    fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
    }

    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: DPAPI filled `out` with a LocalAlloc'd buffer of `cbData` bytes, freed exactly once here.
        unsafe {
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
            LocalFree(Some(HLOCAL(out.pbData.cast())));
            v
        }
    }

    pub fn protect(plain: &[u8], entropy: Option<&[u8]>) -> Result<Vec<u8>> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        let entropy = entropy.map(blob);
        // SAFETY: the blobs point at slices that outlive the call.
        unsafe { CryptProtectData(&blob(plain), PCWSTR::null(), entropy.as_ref().map(|e| e as *const _), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }
            .map_err(|e| Error::with("internal", e))?;
        Ok(take(out))
    }

    pub fn unprotect(sealed: &[u8], entropy: Option<&[u8]>) -> Result<Vec<u8>> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        let entropy = entropy.map(blob);
        // SAFETY: the blobs point at slices that outlive the call.
        unsafe { CryptUnprotectData(&blob(sealed), None, entropy.as_ref().map(|e| e as *const _), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }
            .map_err(|e| Error::with("internal", e))?;
        Ok(take(out))
    }
}

/// Development on other systems only: nothing is encrypted without a password. Release builds refuse to compile there.
#[cfg(not(windows))]
pub mod dpapi {
    use crate::error::Result;

    pub fn protect(plain: &[u8], _entropy: Option<&[u8]>) -> Result<Vec<u8>> {
        Ok(plain.to_vec())
    }
    pub fn unprotect(sealed: &[u8], _entropy: Option<&[u8]>) -> Result<Vec<u8>> {
        Ok(sealed.to_vec())
    }
}

#[cfg(all(not(windows), not(debug_assertions)))]
compile_error!("release builds are Windows only: the vault relies on DPAPI");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_round_trip() {
        let key = Key::from_password("rahasia").unwrap();
        let file = key.seal(b"cookie").unwrap();
        assert!(needs_password(&file));
        assert!(!file.windows(6).any(|w| w == b"cookie"));
        assert_eq!(*open(&file, Some("rahasia")).unwrap().1, b"cookie");
        assert_eq!(open(&file, Some("salah")).err().unwrap().code, "wrongPassword");
        assert_eq!(open(&file, None).err().unwrap().code, "needsPassword");
        assert_ne!(file, key.seal(b"cookie").unwrap(), "fresh nonce every time");
    }

    #[test]
    fn windows_round_trip_and_damage() {
        let file = Key::Windows.seal(b"cookie").unwrap();
        assert!(!needs_password(&file));
        assert_eq!(*open(&file, None).unwrap().1, b"cookie");
        #[cfg(windows)]
        assert!(!file.windows(6).any(|w| w == b"cookie"));
        for bad in [&b""[..], b"RAM2", b"junk", b"RAM2\x01short", b"RAM2\x09abc"] {
            assert_eq!(open(bad, Some("x")).err().unwrap().code, "vaultDamaged");
        }
    }
}
