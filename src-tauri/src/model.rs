use serde::{Deserialize, Serialize};

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// `Default` follows the proxy chosen in the settings.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind", content = "id")]
pub enum ProxyChoice {
    #[default]
    Default,
    Direct,
    Proxy(String),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    #[default]
    Unknown,
    Ok,
    Expired,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    /// Roblox user ID.
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub alias: String,
    pub note: String,
    pub group: String,
    pub avatar: Option<String>,
    pub status: Status,
    pub proxy: ProxyChoice,
    pub added: i64,
    pub last_used: Option<i64>,
    pub last_checked: Option<i64>,
    pub last_refreshed: Option<i64>,
    pub browser_tracker: i64,
    pub cookie: String,
    /// Empty when none is saved. Only ever copied for the user, never sent anywhere.
    pub password: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Proxy {
    pub id: String,
    pub name: String,
    pub url: String,
}

/// Everything secret; this is what gets encrypted.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Vault {
    pub accounts: Vec<Account>,
    pub proxies: Vec<Proxy>,
}

/// An account without its cookie and password: all the UI ever sees.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub alias: String,
    pub note: String,
    pub group: String,
    pub avatar: Option<String>,
    pub status: Status,
    pub proxy: ProxyChoice,
    pub added: i64,
    pub last_used: Option<i64>,
    pub last_checked: Option<i64>,
    pub last_refreshed: Option<i64>,
    pub has_password: bool,
}

impl From<&Account> for AccountView {
    fn from(a: &Account) -> Self {
        let a = a.clone();
        Self {
            id: a.id,
            username: a.username,
            display_name: a.display_name,
            alias: a.alias,
            note: a.note,
            group: a.group,
            avatar: a.avatar,
            status: a.status,
            proxy: a.proxy,
            added: a.added,
            last_used: a.last_used,
            last_checked: a.last_checked,
            last_refreshed: a.last_refreshed,
            has_password: !a.password.is_empty(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyView {
    pub id: String,
    pub name: String,
    pub scheme: String,
    pub address: String,
    pub user: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    #[default]
    Normal,
    BelowNormal,
    Low,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Renderer {
    #[default]
    Default,
    D3d11,
    Vulkan,
    Opengl,
}

/// `None` leaves Roblox's own value alone.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Perf {
    pub enabled: bool,
    pub fps: Option<u32>,
    pub quality: Option<u8>,
    pub volume: Option<u8>,
    pub priority: Priority,
    pub texture: Option<u8>,
    pub msaa: Option<u8>,
    pub renderer: Renderer,
    pub gray_sky: bool,
    pub no_grass: bool,
    pub low_detail: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Game {
    pub place_id: i64,
    pub universe_id: i64,
    pub name: String,
    pub icon: Option<String>,
    pub favorite: bool,
    pub last_played: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub language: String,
    pub hide_names: bool,
    /// Off by default, so opening the app sends no account's cookie anywhere.
    pub check_on_start: bool,
    /// Off by default, for the same reason.
    pub auto_refresh: bool,
    pub refresh_days: u32,
    pub launch_delay: u32,
    pub default_proxy: Option<String>,
    pub perf: Perf,
    pub games: Vec<Game>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            language: "id".into(),
            hide_names: false,
            check_on_start: false,
            auto_refresh: false,
            refresh_days: 14,
            launch_delay: 10,
            default_proxy: None,
            perf: Perf::default(),
            games: Vec::new(),
        }
    }
}
