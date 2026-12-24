//! The open vault and the settings, and how they reach the disk.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tauri::{AppHandle, Emitter};
use zeroize::Zeroizing;

use crate::api::{Api, Session};
use crate::crypto::{self, Key};
use crate::error::{Error, Result};
use crate::model::{Account, Settings, Vault};
use crate::perf::Undo;
use crate::proxy;

pub struct Open {
    pub key: Key,
    pub vault: Vault,
}

pub struct App {
    pub handle: AppHandle,
    pub dir: PathBuf,
    pub api: Api,
    /// `None` while the vault is locked.
    open: Mutex<Option<Open>>,
    settings: Mutex<Settings>,
    pub undo: Mutex<Undo>,
    pub launching: AtomicBool,
    pub stop: AtomicBool,
    /// One batch of cookie calls at a time.
    pub batch: tokio::sync::Mutex<()>,
}

pub fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Never leaves a half-written file, and keeps the previous one as `.bak`.
pub fn write(file: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let ext = |e: &str| file.with_extension(e);
    let mut f = std::fs::File::create(ext("tmp"))?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    if file.exists() {
        std::fs::copy(file, ext("bak"))?;
    }
    std::fs::rename(ext("tmp"), file)?;
    Ok(())
}

fn read_json<T: serde::de::DeserializeOwned + Default>(file: &Path) -> T {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

impl App {
    pub fn load(handle: AppHandle, dir: PathBuf) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&dir)?;
        Ok(Arc::new_cyclic(|me: &std::sync::Weak<App>| {
            let me = me.clone();
            App {
                api: Api::new(Arc::new(move |id, cookie| {
                    if let Some(app) = me.upgrade() {
                        let _ = app.edit_account(id, |a| a.cookie = cookie.to_owned());
                    }
                })),
                settings: Mutex::new(read_json(&dir.join("settings.json"))),
                undo: Mutex::new(read_json(&dir.join("roblox-undo.json"))),
                open: Mutex::default(),
                launching: AtomicBool::default(),
                stop: AtomicBool::default(),
                batch: tokio::sync::Mutex::default(),
                handle,
                dir,
            }
        }))
    }

    fn file(&self) -> PathBuf {
        self.dir.join("accounts.dat")
    }

    /// Opens the vault, making a new one on first run. A file that can't be read is never replaced.
    pub fn unlock(&self, password: Option<&str>) -> Result<()> {
        let mut open = locked(&self.open);
        if open.is_some() {
            return Ok(());
        }
        *open = Some(match std::fs::read(self.file()) {
            Ok(file) => {
                let (key, plain) = crypto::open(&file, password)?;
                Open { key, vault: serde_json::from_slice(&plain).map_err(|_| Error::new("vaultDamaged"))? }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Open { key: Key::Windows, vault: Vault::default() },
            Err(e) => return Err(e.into()),
        });
        Ok(())
    }

    pub fn has_password(&self) -> bool {
        std::fs::read(self.file()).is_ok_and(|f| crypto::needs_password(&f))
    }

    pub fn set_password(&self, current: Option<&str>, new: Option<&str>) -> Result<()> {
        if self.has_password() {
            crypto::open(&std::fs::read(self.file())?, current)?;
        }
        let key = new.map_or(Ok(Key::Windows), Key::from_password)?;
        let mut open = locked(&self.open);
        let open = open.as_mut().ok_or(Error::new("locked"))?;
        save(&self.file(), &key, &open.vault)?;
        // The previous copy still opens the old way.
        let _ = std::fs::remove_file(self.file().with_extension("bak"));
        open.key = key;
        Ok(())
    }

    pub fn read<T>(&self, f: impl FnOnce(&Vault) -> T) -> Result<T> {
        locked(&self.open).as_ref().map(|o| f(&o.vault)).ok_or(Error::new("locked"))
    }

    /// Changes the vault and saves it. When saving fails nothing changes in memory either.
    pub fn edit<T>(&self, f: impl FnOnce(&mut Vault) -> Result<T>) -> Result<T> {
        let mut open = locked(&self.open);
        let open = open.as_mut().ok_or(Error::new("locked"))?;
        let mut next = open.vault.clone();
        let out = f(&mut next)?;
        save(&self.file(), &open.key, &next)?;
        open.vault = next;
        let _ = self.handle.emit("changed", ());
        Ok(out)
    }

    pub fn edit_account(&self, id: i64, f: impl FnOnce(&mut Account)) -> Result<()> {
        self.edit(|v| v.accounts.iter_mut().find(|a| a.id == id).map(f).ok_or(Error::new("noSuchAccount")))
    }

    pub fn settings(&self) -> Settings {
        locked(&self.settings).clone()
    }

    pub fn edit_settings(&self, f: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut s = locked(&self.settings);
        let mut next = s.clone();
        f(&mut next);
        write(&self.dir.join("settings.json"), &serde_json::to_vec_pretty(&next)?)?;
        *s = next;
        let _ = self.handle.emit("changed", ());
        Ok(())
    }

    pub fn session(&self, id: i64) -> Result<Session> {
        let default = self.settings().default_proxy;
        self.read(|v| {
            let a = v.accounts.iter().find(|a| a.id == id).ok_or(Error::new("noSuchAccount"))?;
            Ok(Session { id, cookie: a.cookie.clone(), proxy: proxy::resolve(&a.proxy, default.as_deref(), &v.proxies)? })
        })?
    }

    /// The proxy for calls that belong to no account, such as game names and server lists.
    pub fn default_proxy(&self) -> Result<Option<String>> {
        let default = self.settings().default_proxy;
        self.read(|v| proxy::resolve(&crate::model::ProxyChoice::Default, default.as_deref(), &v.proxies))?
    }

    pub fn save_undo(&self, undo: &Undo) -> Result<()> {
        write(&self.dir.join("roblox-undo.json"), &serde_json::to_vec_pretty(undo)?)
    }
}

fn save(file: &Path, key: &Key, vault: &Vault) -> Result<()> {
    let plain = Zeroizing::new(serde_json::to_vec(vault)?);
    write(file, &key.seal(&plain)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_keeps_the_previous_copy() {
        let d = std::env::temp_dir().join(format!("ram2-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("accounts.dat");
        write(&f, b"one").unwrap();
        write(&f, b"two").unwrap();
        assert_eq!((std::fs::read(&f).unwrap(), std::fs::read(d.join("accounts.bak")).unwrap()), (b"two".to_vec(), b"one".to_vec()));
        assert!(!d.join("accounts.tmp").exists());
    }

    #[test]
    fn nothing_that_uses_cookies_runs_by_itself() {
        let s = Settings::default();
        assert!(!s.auto_refresh && !s.check_on_start && !s.perf.enabled);
        assert_eq!(serde_json::from_str::<Settings>("{}").unwrap(), s);
    }
}
