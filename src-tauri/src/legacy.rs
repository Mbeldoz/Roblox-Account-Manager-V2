//! Reads the old Roblox Account Manager's `AccountData.json`: DPAPI, password locked or plain JSON. Never writes it.

use argon2::{Algorithm, Argon2, Params, Version};
use crypto_secretbox::aead::{Aead, KeyInit};
use crypto_secretbox::{Nonce, XSalsa20Poly1305};
use serde::Deserialize;
use sha2::{Digest, Sha512};
use zeroize::Zeroizing;

use crate::crypto::dpapi;
use crate::error::{Error, Result};
use crate::model::{Account, now};

const HEADER: &[u8] = b"Roblox Account Manager created by ic3w0lf22 @ github.com .......";
const ENTROPY: &[u8] = b"ROBLOX ACCOUNT MANAGER | :) | BROUGHT TO YOU BUY ic3w0lf";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", default)]
#[derive(Default)]
struct Old {
    security_token: Option<String>,
    username: Option<String>,
    #[serde(rename = "UserID")]
    user_id: i64,
    alias: Option<String>,
    description: Option<String>,
    group: Option<String>,
    password: Option<String>,
}

pub fn read(file: &[u8], password: Option<&str>) -> Result<Vec<Account>> {
    let plain = Zeroizing::new(if let Some(body) = file.strip_prefix(HEADER) {
        unlock(body, password.ok_or(Error::new("needsPassword"))?)?
    } else {
        // The old app also falls back to plain JSON.
        match dpapi::unprotect(file, Some(ENTROPY)) {
            Ok(p) => p,
            Err(_) if file.trim_ascii_start().starts_with(b"[") => file.to_vec(),
            Err(_) => return Err(Error::new("legacyUnreadable")),
        }
    });
    let old: Vec<Old> = serde_json::from_slice(&plain).map_err(|_| Error::new("legacyUnreadable"))?;
    Ok(old.into_iter().filter_map(convert).collect())
}

fn convert(o: Old) -> Option<Account> {
    let cookie = o.security_token.filter(|c| !c.is_empty())?;
    let username = o.username.unwrap_or_default();
    (o.user_id > 0).then(|| Account {
        id: o.user_id,
        display_name: username.clone(),
        username,
        alias: o.alias.unwrap_or_default(),
        note: o.description.unwrap_or_default(),
        group: o.group.filter(|g| g != "Default").unwrap_or_default(),
        cookie,
        password: o.password.unwrap_or_default(),
        added: now(),
        ..Account::default()
    })
}

// libsodium: SHA-512 of the password, then crypto_pwhash (Argon2i13, moderate) and crypto_secretbox_easy.
fn unlock(body: &[u8], password: &str) -> Result<Vec<u8>> {
    if body.len() < 16 + 24 + 16 {
        return Err(Error::new("legacyUnreadable"));
    }
    let (salt, rest) = body.split_at(16);
    let (nonce, sealed) = rest.split_at(24);
    let params = Params::new(128 * 1024, 6, 1, Some(32)).map_err(|e| Error::with("internal", e))?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2i, Version::V0x13, params)
        .hash_password_into(&Sha512::digest(password.as_bytes()), salt, &mut *key)
        .map_err(|e| Error::with("internal", e))?;
    XSalsa20Poly1305::new((&*key).into()).decrypt(Nonce::from_slice(nonce), sealed).map_err(|_| Error::new("wrongPassword"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made with PyNaCl (real libsodium), see tests/make_legacy_fixture.py.
    const LOCKED: &[u8] = include_bytes!("../tests/legacy-locked.bin");

    #[test]
    fn password_locked_file() {
        assert_eq!(read(LOCKED, None).unwrap_err().code, "needsPassword");
        assert_eq!(read(LOCKED, Some("salah")).unwrap_err().code, "wrongPassword");
        let a = read(LOCKED, Some("hunter2")).unwrap();
        assert_eq!(a.len(), 2);
        assert_eq!((a[0].id, a[0].username.as_str(), a[0].alias.as_str(), a[0].group.as_str()), (156, "builderman", "Utama", ""));
        assert_eq!((a[1].note.as_str(), a[1].group.as_str(), a[1].cookie.as_str()), ("catatan", "Alts", "COOKIE_B"));
    }

    #[test]
    fn plain_and_garbage() {
        let a = read(br#"[{"SecurityToken":"c","Username":"u","UserID":5,"Group":null,"Password":"p:w","Fields":{},"Valid":true}, {"Username":"no cookie","UserID":6}]"#, None).unwrap();
        assert_eq!((a.len(), a[0].password.as_str()), (1, "p:w"));
        assert_eq!(read(b"garbage", None).unwrap_err().code, "legacyUnreadable");
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_file() {
        let sealed = dpapi::protect(br#"[{"SecurityToken":"c","Username":"u","UserID":5}]"#, Some(ENTROPY)).unwrap();
        assert_eq!(read(&sealed, None).unwrap()[0].id, 5);
        let other = dpapi::protect(b"[]", None).unwrap();
        assert_eq!(read(&other, None).unwrap_err().code, "legacyUnreadable");
    }
}
