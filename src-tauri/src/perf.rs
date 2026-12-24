//! Roblox's own settings file and the FastFlags Roblox still allows. Both are read by the client as it starts.
//! Everything written is remembered together with what was there before, so turning this off puts it back.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::model::{Perf, Renderer};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Change {
    before: Option<String>,
    ours: String,
}

type Changes = BTreeMap<String, Change>;

/// By file path.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Undo(BTreeMap<PathBuf, Changes>);

/// What each key should hold: ours where wanted, else what it held before us.
/// A value that is no longer ours was changed by the user since, and becomes the new "before".
fn plan(changes: &mut Changes, want: &BTreeMap<String, String>, now: impl Fn(&str) -> Option<String>) -> Vec<(String, Option<String>)> {
    let keys: std::collections::BTreeSet<String> = changes.keys().chain(want.keys()).cloned().collect();
    let mut out = Vec::new();
    for key in keys {
        let current = now(&key);
        let before = match changes.remove(&key) {
            Some(c) if current.as_deref() == Some(&c.ours) => c.before,
            _ => current.clone(),
        };
        let value = match want.get(&key) {
            Some(ours) => {
                changes.insert(key.clone(), Change { before, ours: ours.clone() });
                Some(ours.clone())
            }
            None => before,
        };
        if value != current {
            out.push((key, value));
        }
    }
    out
}

fn replace(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let readonly = std::fs::metadata(file).ok().map(|m| m.permissions()).filter(|p| p.readonly());
    if let Some(p) = &readonly {
        let mut p = p.clone();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        std::fs::set_permissions(file, p)?;
    }
    let tmp = file.with_extension("ram2-tmp");
    let done = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, file));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    if let Some(p) = readonly {
        std::fs::set_permissions(file, p)?;
    }
    done
}

fn read(file: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(file) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// ---- GlobalBasicSettings_13.xml ----

const EMPTY_XML: &str = "<roblox version=\"4\">\n\t<Item class=\"UserGameSettings\" referent=\"RBX0\">\n\t\t<Properties>\n\t\t</Properties>\n\t</Item>\n</roblox>\n";

fn tag(name: &str) -> &'static str {
    match name {
        "SavedQualityLevel" => "token",
        "MasterVolume" => "float",
        _ => "int",
    }
}

fn wanted_xml(p: &Perf) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    if let Some(f) = p.fps {
        m.insert("FramerateCap".into(), f.clamp(5, 360).to_string());
    }
    if let Some(q) = p.quality {
        // The slider has 10 steps, the engine 21 levels.
        let q = u32::from(q.clamp(1, 10));
        m.insert("SavedQualityLevel".into(), q.to_string());
        m.insert("GraphicsQualityLevel".into(), (1 + (q - 1) * 20 / 9).to_string());
    }
    if let Some(v) = p.volume {
        m.insert("MasterVolume".into(), format!("{}", f64::from(v.min(100)) / 100.0));
    }
    m
}

fn xml_get(text: &str, name: &str) -> Option<String> {
    let open = format!("<{} name=\"{name}\">", tag(name));
    let start = text.find(&open)? + open.len();
    Some(text[start..start + text[start..].find('<')?].trim().to_owned())
}

fn xml_set(text: &str, name: &str, value: Option<&str>) -> String {
    let (open, close) = (format!("<{} name=\"{name}\">", tag(name)), format!("</{}>", tag(name)));
    let element = value.map(|v| format!("{open}{v}{close}"));
    if let Some(start) = text.find(&open) {
        let Some(len) = text[start..].find(&close) else { return text.into() };
        return format!("{}{}{}", &text[..start], element.unwrap_or_default(), &text[start + len + close.len()..]);
    }
    match (element, text.find("</Properties>")) {
        (Some(e), Some(i)) => format!("{}\t{e}\n\t\t{}", &text[..i], &text[i..]),
        _ => text.into(),
    }
}

fn apply_xml(file: &Path, want: &BTreeMap<String, String>, undo: &mut Undo) -> Result<()> {
    if want.is_empty() && !undo.0.contains_key(file) {
        return Ok(());
    }
    let Some(text) = read(file)?.or_else(|| (!want.is_empty()).then(|| EMPTY_XML.to_owned())) else { return Ok(()) };
    if !text.trim_end().ends_with("</roblox>") {
        return Err(Error::new("robloxFileBusy"));
    }
    let mut changes = undo.0.get(file).cloned().unwrap_or_default();
    let edits = plan(&mut changes, want, |k| xml_get(&text, k));
    if !edits.is_empty() {
        replace(file, &edits.iter().fold(text, |t, (k, v)| xml_set(&t, k, v.as_deref())))?;
    }
    undo.keep(file, changes);
    Ok(())
}

// ---- ClientAppSettings.json ----

fn wanted_flags(p: &Perf) -> BTreeMap<String, String> {
    let mut f: Vec<(&str, String)> = Vec::new();
    if let Some(t) = p.texture {
        f.push(("DFFlagTextureQualityOverrideEnabled", "True".into()));
        f.push(("DFIntTextureQualityOverride", t.min(3).to_string()));
    }
    if let Some(m) = p.msaa.filter(|m| [1, 2, 4].contains(m)) {
        f.push(("FIntDebugForceMSAASamples", m.to_string()));
    }
    match p.renderer {
        Renderer::Default => {}
        Renderer::D3d11 => f.push(("FFlagDebugGraphicsPreferD3D11", "True".into())),
        Renderer::Vulkan => f.push(("FFlagDebugGraphicsPreferVulkan", "True".into())),
        Renderer::Opengl => f.push(("FFlagDebugGraphicsPreferOpenGL", "True".into())),
    }
    if p.gray_sky {
        f.push(("FFlagDebugSkyGray", "True".into()));
    }
    if p.no_grass {
        f.push(("FIntFRMMinGrassDistance", "0".into()));
        f.push(("FIntFRMMaxGrassDistance", "0".into()));
    }
    if p.low_detail {
        for k in ["", "L12", "L23", "L34"] {
            f.push((["DFIntCSGLevelOfDetailSwitchingDistance", k].concat().leak(), "0".into()));
        }
    }
    f.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn apply_flags(file: &Path, want: &BTreeMap<String, String>, undo: &mut Undo) -> Result<()> {
    if want.is_empty() && !undo.0.contains_key(file) {
        return Ok(());
    }
    let Some(text) = read(file)?.or_else(|| (!want.is_empty()).then(String::new)) else {
        undo.0.remove(file);
        return Ok(());
    };
    let mut flags: Map<String, Value> = match text.trim() {
        "" => Map::new(),
        t => serde_json::from_str(t).map_err(|_| Error::with("flagsUnreadable", file.display()))?,
    };
    let as_text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
    let mut changes = undo.0.get(file).cloned().unwrap_or_default();
    let edits = plan(&mut changes, want, |k| flags.get(k).map(as_text));
    let edited = !edits.is_empty();
    for (k, v) in edits {
        match v {
            Some(v) => flags.insert(k, Value::String(v)),
            None => flags.remove(&k),
        };
    }
    if edited {
        replace(file, &serde_json::to_string_pretty(&flags)?)?;
    }
    undo.keep(file, changes);
    Ok(())
}

impl Undo {
    fn keep(&mut self, file: &Path, changes: Changes) {
        if changes.is_empty() {
            self.0.remove(file);
        } else {
            self.0.insert(file.to_owned(), changes);
        }
    }
}

fn settings_file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Roblox").join("GlobalBasicSettings_13.xml"))
}

fn flags_file(player: &Path) -> Option<PathBuf> {
    Some(player.parent()?.join("ClientSettings").join("ClientAppSettings.json"))
}

/// Makes the files match `perf`; with `enabled` off, puts back what was there. `player` is RobloxPlayerBeta.exe.
pub fn apply(perf: &Perf, player: Option<&Path>, undo: &mut Undo) -> Result<()> {
    let (xml, flags) = if perf.enabled { (wanted_xml(perf), wanted_flags(perf)) } else { Default::default() };
    // Files touched before may belong to a Roblox version that has since been replaced.
    let mut jobs: BTreeMap<PathBuf, BTreeMap<String, String>> = undo.0.keys().map(|f| (f.clone(), BTreeMap::new())).collect();
    if let Some(f) = settings_file() {
        jobs.insert(f, xml);
    }
    if let Some(f) = player.and_then(flags_file) {
        jobs.insert(f, flags);
    }
    let mut first_error = None;
    for (file, want) in jobs {
        let done = if file.extension().is_some_and(|e| e == "xml") { apply_xml(&file, &want, undo) } else { apply_flags(&file, &want, undo) };
        if let Err(e) = done {
            first_error.get_or_insert(e);
        }
    }
    first_error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<roblox version=\"4\">\n\t<Item class=\"UserGameSettings\">\n\t\t<Properties>\n\t\t\t<int name=\"FramerateCap\">240</int>\n\t\t\t<token name=\"SavedQualityLevel\">0</token>\n\t\t\t<bool name=\"Fullscreen\">true</bool>\n\t\t</Properties>\n\t</Item>\n</roblox>";

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("ram2-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn low() -> Perf {
        Perf { enabled: true, fps: Some(30), quality: Some(1), volume: Some(25), texture: Some(0), gray_sky: true, ..Perf::default() }
    }

    #[test]
    fn xml_is_changed_and_put_back_exactly() {
        let f = dir().join("s.xml");
        std::fs::write(&f, XML).unwrap();
        let mut undo = Undo::default();
        apply_xml(&f, &wanted_xml(&low()), &mut undo).unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        for part in ["<int name=\"FramerateCap\">30</int>", "<token name=\"SavedQualityLevel\">1</token>", "<int name=\"GraphicsQualityLevel\">1</int>", "<float name=\"MasterVolume\">0.25</float>", "<bool name=\"Fullscreen\">true</bool>"] {
            assert!(t.contains(part), "{part}\n{t}");
        }
        // Applying again must not take our own values for the user's.
        apply_xml(&f, &wanted_xml(&low()), &mut undo).unwrap();
        apply_xml(&f, &BTreeMap::new(), &mut undo).unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        assert_eq!(t.split_whitespace().collect::<String>(), XML.split_whitespace().collect::<String>());
        assert!(undo.0.is_empty());
    }

    #[test]
    fn what_the_user_changes_in_game_wins_when_put_back() {
        let f = dir().join("s.xml");
        std::fs::write(&f, XML).unwrap();
        let mut undo = Undo::default();
        apply_xml(&f, &wanted_xml(&low()), &mut undo).unwrap();
        let t = std::fs::read_to_string(&f).unwrap().replace(">30<", ">144<");
        std::fs::write(&f, t).unwrap();
        apply_xml(&f, &BTreeMap::new(), &mut undo).unwrap();
        assert_eq!(xml_get(&std::fs::read_to_string(&f).unwrap(), "FramerateCap").unwrap(), "144");
    }

    #[test]
    fn a_half_written_settings_file_is_left_alone() {
        let f = dir().join("s.xml");
        std::fs::write(&f, &XML[..60]).unwrap();
        assert_eq!(apply_xml(&f, &wanted_xml(&low()), &mut Undo::default()).unwrap_err().code, "robloxFileBusy");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), &XML[..60]);
    }

    #[test]
    fn flags_keep_the_users_own() {
        let f = dir().join("ClientSettings").join("c.json");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, r#"{"FFlagMine":"True","DFIntTextureQualityOverride":"3"}"#).unwrap();
        let mut undo = Undo::default();
        let json = |f: &Path| serde_json::from_str::<Value>(&std::fs::read_to_string(f).unwrap()).unwrap();
        apply_flags(&f, &wanted_flags(&low()), &mut undo).unwrap();
        assert_eq!(json(&f)["DFIntTextureQualityOverride"], "0");
        assert_eq!(json(&f)["FFlagMine"], "True");
        apply_flags(&f, &BTreeMap::new(), &mut undo).unwrap();
        assert_eq!(json(&f), serde_json::json!({"FFlagMine":"True","DFIntTextureQualityOverride":"3"}));
    }

    #[test]
    fn quality_covers_the_whole_range() {
        let level = |q| wanted_xml(&Perf { quality: Some(q), ..Perf::default() })["GraphicsQualityLevel"].clone();
        assert_eq!((level(1).as_str(), level(10).as_str()), ("1", "21"));
    }

    #[test]
    fn changes_nothing_when_off() {
        let player = dir().join("RobloxPlayerBeta.exe");
        apply(&Perf { enabled: false, ..low() }, Some(&player), &mut Undo::default()).unwrap();
        assert!(!player.parent().unwrap().join("ClientSettings").exists());
    }
}
