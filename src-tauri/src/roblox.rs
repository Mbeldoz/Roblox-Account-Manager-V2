//! Finds the installed Roblox (or Bloxstrap and friends) and starts it. The running client is never touched:
//! no mutex, no injection, no closing. Running several clients is up to whatever multi-instance tool the user has.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::model::Priority;

const PLAYER: &str = "RobloxPlayerBeta.exe";

#[derive(Debug, Clone, Default)]
pub struct Install {
    /// What `roblox-player:` links open, and its arguments before the link.
    pub handler: Option<(PathBuf, Vec<String>)>,
    pub player: Option<PathBuf>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallView {
    pub installed: bool,
    /// Bloxstrap or another launcher, when one is in charge.
    pub launcher: Option<String>,
    pub version: Option<String>,
}

/// Splits a registry command such as `"C:\…\Bloxstrap.exe" -player "%1"`.
fn split_command(command: &str) -> Option<(PathBuf, Vec<String>)> {
    let command = command.trim();
    let (exe, rest) = match command.strip_prefix('"') {
        Some(rest) => rest.split_once('"')?,
        None => command.split_at(command.to_ascii_lowercase().find(".exe")? + 4),
    };
    let before = rest.split_whitespace().take_while(|w| !w.contains("%1")).map(str::to_owned).collect();
    (!exe.is_empty()).then(|| (PathBuf::from(exe), before))
}

fn file_is(path: &Path, name: &str) -> bool {
    path.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

fn newest_player(versions: &Path) -> Option<PathBuf> {
    let found = std::fs::read_dir(versions).ok()?.flatten().filter_map(|e| {
        let exe = e.path().join(PLAYER);
        Some((std::fs::metadata(&exe).ok()?.modified().ok()?, exe))
    });
    found.max_by_key(|(t, _)| *t).map(|(_, p)| p)
}

pub fn find() -> Install {
    let handler = registry_handler().and_then(|c| split_command(&c)).filter(|(exe, _)| exe.is_file());
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some((exe, _)) = &handler {
        if file_is(exe, PLAYER) {
            return Install { player: Some(exe.clone()), handler };
        }
        // Bloxstrap keeps Versions next to itself; Roblox's own launcher sits inside one version.
        dirs.extend(exe.parent().map(|d| d.join("Versions")));
        if let Some(player) = exe.parent().map(|d| d.join(PLAYER)).filter(|p| p.is_file()) {
            return Install { player: Some(player), handler };
        }
    }
    for var in ["LOCALAPPDATA", "ProgramFiles(x86)", "ProgramFiles"] {
        dirs.extend(std::env::var_os(var).map(|d| PathBuf::from(d).join("Roblox").join("Versions")));
    }
    let player = dirs.iter().find_map(|d| newest_player(d));
    Install { handler, player }
}

impl Install {
    pub fn view(&self) -> InstallView {
        let own = |p: &Path| ["RobloxPlayerBeta.exe", "RobloxPlayerLauncher.exe", "RobloxPlayerInstaller.exe"].iter().any(|n| file_is(p, n));
        InstallView {
            installed: self.handler.is_some() || self.player.is_some(),
            launcher: self.handler.as_ref().filter(|(p, _)| !own(p)).and_then(|(p, _)| Some(p.file_stem()?.to_string_lossy().into_owned())),
            version: self.player.as_ref().and_then(|p| Some(p.parent()?.file_name()?.to_string_lossy().into_owned())),
        }
    }

    /// The client inherits a lowered priority from us at birth, so its process never has to be opened.
    pub fn start(&self, link: &str, priority: Priority) -> Result<()> {
        let (exe, args) = match (&self.handler, &self.player) {
            (Some((exe, args)), _) => (exe.clone(), args.clone()),
            (None, Some(p)) => (p.clone(), Vec::new()),
            _ => return Err(Error::new("robloxMissing")),
        };
        // The link is percent-encoded, so it can't break out of the quotes.
        if link.contains(['"', ' ']) {
            return Err(Error::new("internal"));
        }
        let mut cmd = std::process::Command::new(&exe);
        cmd.args(args).arg(link);
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS};
            cmd.creation_flags(match priority {
                Priority::Normal => NORMAL_PRIORITY_CLASS.0,
                Priority::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS.0,
                Priority::Low => IDLE_PRIORITY_CLASS.0,
            });
        }
        #[cfg(not(windows))]
        let _ = priority;
        cmd.spawn().map(drop).map_err(|e| Error::with("startFailed", e))
    }
}

#[cfg(windows)]
fn registry_handler() -> Option<String> {
    use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::{PCWSTR, w};
    let mut buf = [0u16; 2048];
    let mut len = size_of_val(&buf) as u32;
    // SAFETY: `buf` holds `len` bytes, the most the call writes. HKCR already prefers the user's own handler.
    let r = unsafe {
        RegGetValueW(HKEY_CLASSES_ROOT, w!("roblox-player\\shell\\open\\command"), PCWSTR::null(), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
    };
    r.ok().ok()?;
    Some(String::from_utf16_lossy(&buf[..len as usize / 2]).trim_end_matches('\0').to_owned())
}

#[cfg(not(windows))]
fn registry_handler() -> Option<String> {
    std::env::var("RAM2_FAKE_HANDLER").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_registry_commands() {
        let split = |c| split_command(c).map(|(p, a)| (p.to_string_lossy().into_owned(), a));
        assert_eq!(split(r#""C:\B x\Bloxstrap.exe" -player "%1""#), Some((r"C:\B x\Bloxstrap.exe".into(), vec!["-player".into()])));
        assert_eq!(split(r"C:\R\RobloxPlayerBeta.exe %1"), Some((r"C:\R\RobloxPlayerBeta.exe".into(), vec![])));
        assert_eq!(split(""), None);
    }

    #[test]
    fn nothing_installed_is_an_error() {
        assert_eq!(Install::default().start("roblox-player:1", Priority::Normal).unwrap_err().code, "robloxMissing");
        assert!(!Install::default().view().installed);
    }
}
