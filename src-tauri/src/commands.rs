use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{Emitter, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use uuid::Uuid;

use crate::api::{Found, ServerPage, Session, find_cookies};
use crate::error::{Error, Result};
use crate::model::{Account, AccountView, Game, Proxy, ProxyChoice, ProxyView, Settings, Status, now};
use crate::roblox::{self, InstallView};
use crate::state::{App, locked};
use crate::target::{self, Target};
use crate::{browser, legacy, perf, proxy};

type S<'a> = State<'a, Arc<App>>;

/// Between two accounts when a batch uses their cookies, so Roblox doesn't see a burst from one address.
const BATCH_GAP: Duration = Duration::from_millis(1500);
const GAMES_KEPT: usize = 24;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    locked: bool,
    has_password: bool,
    accounts: Vec<AccountView>,
    proxies: Vec<ProxyView>,
    settings: Settings,
}

/// Reads local files only.
#[tauri::command]
pub fn snapshot(app: S) -> Result<Snapshot> {
    let has_password = app.has_password();
    if !has_password {
        app.unlock(None)?;
    }
    let lists = app.read(|v| (v.accounts.iter().map(AccountView::from).collect(), v.proxies.iter().map(ProxyView::from).collect()));
    let (locked, (accounts, proxies)) = lists.map_or((true, Default::default()), |l| (false, l));
    Ok(Snapshot { locked, has_password, accounts, proxies, settings: app.settings() })
}

#[tauri::command]
pub async fn unlock(app: S<'_>, password: String) -> Result<()> {
    app.unlock(Some(&password))?;
    crate::on_unlocked(&app);
    Ok(())
}

#[tauri::command]
pub async fn set_password(app: S<'_>, current: Option<String>, new: Option<String>) -> Result<()> {
    let new = new.filter(|p| !p.is_empty());
    if new.as_ref().is_some_and(|p| p.chars().count() < 4) {
        return Err(Error::new("shortPassword"));
    }
    app.set_password(current.as_deref(), new.as_deref())
}

// ---- adding accounts ----

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    added: usize,
    updated: usize,
    failed: Vec<Error>,
}

/// Adds the account, or gives a known one its new cookie and keeps everything else about it.
fn put(app: &App, new: Account) -> Result<bool> {
    app.edit(|v| {
        if let Some(a) = v.accounts.iter_mut().find(|a| a.id == new.id) {
            a.cookie = new.cookie;
            if !new.password.is_empty() {
                a.password = new.password;
            }
            a.username = new.username;
            a.display_name = new.display_name;
            a.avatar = new.avatar.or(a.avatar.take());
            a.status = new.status;
            a.last_checked = new.last_checked.or(a.last_checked);
            return Ok(false);
        }
        v.accounts.push(Account { browser_tracker: tracker(), ..new });
        Ok(true)
    })
}

fn tracker() -> i64 {
    1_000_000_000_000_000 + (Uuid::new_v4().as_u128() % 8_000_000_000_000_000) as i64
}

async fn add_cookie(app: &App, Found { cookie, password }: Found, choice: ProxyChoice, group: &str) -> Result<bool> {
    let proxy = app.read(|v| proxy::resolve(&choice, app.settings().default_proxy.as_deref(), &v.proxies))??;
    let session = Session { id: 0, cookie, proxy };
    let (user, newer) = app.api.whoami(&session).await?;
    let avatar = app.api.avatars(&[user.id], session.proxy.as_deref()).await.ok().and_then(|mut m| m.remove(&user.id));
    put(
        app,
        Account {
            id: user.id,
            display_name: if user.display_name.is_empty() { user.name.clone() } else { user.display_name },
            username: user.name,
            group: group.trim().to_owned(),
            avatar,
            status: Status::Ok,
            proxy: choice,
            added: now(),
            last_checked: Some(now()),
            cookie: newer.unwrap_or(session.cookie),
            password,
            ..Account::default()
        },
    )
}

#[tauri::command]
pub async fn add_by_login(app: S<'_>, title: String, proxy: ProxyChoice, group: String) -> Result<Added> {
    let url = app.read(|v| proxy::resolve(&proxy, app.settings().default_proxy.as_deref(), &v.proxies))??;
    let cookie = browser::sign_in(&app.handle, &app.dir, title, url.as_deref()).await?;
    let added = add_cookie(&app, Found { cookie, password: String::new() }, proxy, &group).await?;
    Ok(Added { added: added.into(), updated: (!added).into(), failed: Vec::new() })
}

#[tauri::command]
pub async fn add_by_cookies(app: S<'_>, text: String, proxy: ProxyChoice, group: String) -> Result<Added> {
    let cookies = find_cookies(&text);
    if cookies.is_empty() {
        return Err(Error::new("noCookies"));
    }
    let _one = app.batch.lock().await;
    let mut out = Added::default();
    for (i, found) in cookies.into_iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(BATCH_GAP).await;
        }
        match add_cookie(&app, found, proxy.clone(), &group).await {
            Ok(true) => out.added += 1,
            Ok(false) => out.updated += 1,
            Err(e) => {
                let give_up = e.code == "rateLimited" || e.code == "proxyFailed";
                out.failed.push(e);
                if give_up {
                    break;
                }
            }
        }
    }
    Ok(out)
}

/// Makes no request: the old file already names every account.
#[tauri::command]
pub async fn import_legacy(app: S<'_>, path: String, password: Option<String>) -> Result<Added> {
    let file = std::fs::read(path)?;
    let list = legacy::read(&file, password.as_deref())?;
    app.edit(|v| {
        let mut out = Added::default();
        for new in list {
            // The account here is at least as fresh as the old app's copy.
            if let Some(a) = v.accounts.iter_mut().find(|a| a.id == new.id) {
                if a.password.is_empty() {
                    a.password = new.password;
                }
                out.updated += 1;
                continue;
            }
            out.added += 1;
            v.accounts.push(Account { browser_tracker: tracker(), ..new });
        }
        Ok(out)
    })
}

// ---- editing accounts ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    alias: Option<String>,
    note: Option<String>,
    group: Option<String>,
    proxy: Option<ProxyChoice>,
    /// Empty removes the saved one.
    password: Option<String>,
}

#[tauri::command]
pub fn update_accounts(app: S, ids: Vec<i64>, patch: Patch) -> Result<()> {
    let clip = |s: &str, n: usize| s.trim().chars().take(n).collect::<String>();
    app.edit(|v| {
        for a in v.accounts.iter_mut().filter(|a| ids.contains(&a.id)) {
            if let Some(x) = &patch.alias {
                a.alias = clip(x, 50);
            }
            if let Some(x) = &patch.note {
                a.note = clip(x, 5000);
            }
            if let Some(x) = &patch.group {
                a.group = clip(x, 50);
            }
            if let Some(x) = &patch.proxy {
                a.proxy = x.clone();
            }
            if let Some(x) = &patch.password {
                a.password = x.chars().take(200).collect();
            }
        }
        Ok(())
    })
}

/// Moves the accounts, in their current order, before another one and into its group; at the end when `before` is none.
#[tauri::command]
pub fn move_accounts(app: S, ids: Vec<i64>, before: Option<i64>, group: String) -> Result<()> {
    app.edit(|v| {
        if before.is_some_and(|b| ids.contains(&b)) {
            return Ok(());
        }
        let (mut moved, mut rest): (Vec<_>, Vec<_>) = std::mem::take(&mut v.accounts).into_iter().partition(|a| ids.contains(&a.id));
        moved.iter_mut().for_each(|a| a.group.clone_from(&group));
        let at = before.and_then(|b| rest.iter().position(|a| a.id == b)).unwrap_or(rest.len());
        rest.splice(at..at, moved);
        v.accounts = rest;
        Ok(())
    })
}

#[tauri::command]
pub fn remove_accounts(app: S, ids: Vec<i64>) -> Result<()> {
    app.edit(|v| {
        v.accounts.retain(|a| !ids.contains(&a.id));
        Ok(())
    })?;
    for id in ids {
        browser::close(&app.handle, id);
        browser::forget(&app.dir, id);
    }
    Ok(())
}

#[tauri::command]
pub fn copy_cookie(app: S, id: i64) -> Result<()> {
    let cookie = app.session(id)?.cookie;
    app.handle.clipboard().write_text(cookie).map_err(|e| Error::with("internal", e))
}

#[tauri::command]
pub fn copy_password(app: S, id: i64) -> Result<()> {
    let password = app.read(|v| v.accounts.iter().find(|a| a.id == id).map(|a| a.password.clone()))?.unwrap_or_default();
    app.handle.clipboard().write_text(password).map_err(|e| Error::with("internal", e))
}

#[tauri::command]
pub fn copy_text(app: S, text: String) -> Result<()> {
    app.handle.clipboard().write_text(text).map_err(|e| Error::with("internal", e))
}

// ---- cookies ----

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Step {
    id: i64,
    error: Option<Error>,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Job {
    /// Asks Roblox whether the cookie still works. Changes nothing.
    Check,
    /// Trades the cookie for a new one.
    Refresh,
    /// Signs the account out everywhere else, which also gives a new cookie.
    SignOutOthers,
}

async fn cookie_job(app: &App, id: i64, job: Job) -> Result<()> {
    let s = app.session(id)?;
    let done = match job {
        Job::Check => app.api.whoami(&s).await.map(|(u, _)| Some(u)),
        // `reissue` answers with the cookie that the rotation sink has already saved.
        Job::Refresh => app.api.refresh(&s).await.map(|_| None),
        Job::SignOutOthers => app.api.sign_out_others(&s).await.map(|_| None),
    };
    match done {
        Ok(user) => {
            let avatar = app.api.avatars(&[id], s.proxy.as_deref()).await.ok().and_then(|mut m| m.remove(&id));
            app.edit_account(id, |a| {
                if let Some(u) = user {
                    a.username = u.name;
                    if !u.display_name.is_empty() {
                        a.display_name = u.display_name;
                    }
                } else {
                    a.last_refreshed = Some(now());
                }
                a.avatar = avatar.or(a.avatar.take());
                a.status = Status::Ok;
                a.last_checked = Some(now());
            })
        }
        Err(e) => {
            if e.code == "cookieExpired" {
                app.edit_account(id, |a| {
                    a.status = Status::Expired;
                    a.last_checked = Some(now());
                })?;
            }
            Err(e)
        }
    }
}

/// One account after another. `every` spaces them further apart than usual.
pub async fn run_jobs(app: &App, ids: Vec<i64>, job: Job, every: Duration) -> Vec<Error> {
    let _one = app.batch.lock().await;
    let mut failed = Vec::new();
    for (i, id) in ids.into_iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(every).await;
        }
        let error = cookie_job(app, id, job).await.err();
        let _ = app.handle.emit("job", Step { id, error: error.clone() });
        if let Some(e) = error {
            let give_up = e.code == "rateLimited";
            failed.push(e);
            if give_up {
                break;
            }
        }
    }
    failed
}

#[tauri::command]
pub async fn cookies(app: S<'_>, ids: Vec<i64>, job: Job) -> Result<Vec<Error>> {
    Ok(run_jobs(&app, ids, job, BATCH_GAP).await)
}

#[tauri::command]
pub async fn browse(app: S<'_>, id: i64) -> Result<()> {
    let s = app.session(id)?;
    let name = app.read(|v| v.accounts.iter().find(|a| a.id == id).map(|a| a.username.clone()))?.unwrap_or_default();
    let hide = app.settings().hide_names;
    let mut title = if hide { "Roblox".to_owned() } else { format!("Roblox — {name}") };
    if let Some(url) = &s.proxy
        && let Some(p) = app.read(|v| v.proxies.iter().find(|p| p.url == *url).map(|p| p.name.clone()))?
    {
        title += &format!(" · proxy {p}");
    }
    let (me, proxy) = (app.inner().clone(), s.proxy.clone());
    browser::browse(&app.handle, &app.dir, title, id, s.cookie, s.proxy.as_deref(), move |cookie| {
        let (me, s) = (me.clone(), Session { id: 0, cookie, proxy: proxy.clone() });
        tauri::async_runtime::spawn(async move {
            // Someone may have signed in to another account in that window.
            if let Ok((u, newer)) = me.api.whoami(&s).await
                && u.id == id
            {
                let _ = me.edit_account(id, |a| a.cookie = newer.unwrap_or(s.cookie));
            }
        });
    })
    .await
}

// ---- proxies ----

#[tauri::command]
pub fn add_proxies(app: S, text: String) -> Result<Vec<String>> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let urls = lines.into_iter().map(proxy::parse).collect::<Result<Vec<_>>>()?;
    app.edit(|v| {
        let mut ids = Vec::new();
        for url in urls {
            let known = v.proxies.iter().find(|p| p.url == url).map(|p| p.id.clone());
            ids.push(known.unwrap_or_else(|| {
                let id = Uuid::new_v4().to_string();
                v.proxies.push(Proxy { id: id.clone(), name: proxy::parts(&url).address, url });
                id
            }));
        }
        Ok(ids)
    })
}

#[tauri::command]
pub fn rename_proxy(app: S, id: String, name: String) -> Result<()> {
    app.edit(|v| {
        if let Some(p) = v.proxies.iter_mut().find(|p| p.id == id) {
            p.name = Some(name.trim()).filter(|n| !n.is_empty()).map_or_else(|| proxy::parts(&p.url).address, |n| n.chars().take(50).collect());
        }
        Ok(())
    })
}

/// Refused while something uses it: those accounts would otherwise go out on the PC's own address.
#[tauri::command]
pub fn remove_proxy(app: S, id: String) -> Result<()> {
    let is_default = app.settings().default_proxy.as_ref() == Some(&id);
    app.edit(|v| {
        let used = v.accounts.iter().filter(|a| a.proxy == ProxyChoice::Proxy(id.clone())).count();
        if used > 0 || is_default {
            return Err(Error::with("proxyInUse", used));
        }
        v.proxies.retain(|p| p.id != id);
        Ok(())
    })
}

#[tauri::command]
pub async fn test_proxy(app: S<'_>, id: String) -> Result<u64> {
    let url = app.read(|v| proxy::resolve(&ProxyChoice::Proxy(id), None, &v.proxies))??;
    app.api.ping(url.as_deref()).await
}

// ---- settings and performance ----

#[tauri::command]
pub async fn save_settings(app: S<'_>, settings: Settings) -> Result<()> {
    let before = app.settings();
    if settings.default_proxy != before.default_proxy
        && let Some(id) = &settings.default_proxy
        && !app.read(|v| v.proxies.iter().any(|p| p.id == *id))?
    {
        return Err(Error::new("proxyMissing"));
    }
    let perf_changed = settings.perf != before.perf;
    // The game list changes on its own, so the UI's copy of it may be old.
    app.edit_settings(|s| {
        let games = std::mem::take(&mut s.games);
        *s = Settings {
            launch_delay: settings.launch_delay.min(300),
            refresh_days: settings.refresh_days.clamp(1, 90),
            games,
            ..settings
        };
    })?;
    if perf_changed { apply_perf(&app) } else { Ok(()) }
}

fn apply_perf(app: &App) -> Result<()> {
    let mut undo = locked(&app.undo);
    let done = perf::apply(&app.settings().perf, roblox::find().player.as_deref(), &mut undo);
    app.save_undo(&undo)?;
    done
}

#[tauri::command]
pub async fn roblox_install() -> InstallView {
    roblox::find().view()
}

// ---- games and launching ----

async fn look_up(app: &App, place_id: i64) -> Result<Game> {
    let known = app.settings().games.into_iter().find(|g| g.place_id == place_id && g.icon.is_some() && !g.name.is_empty());
    if let Some(g) = known {
        return Ok(g);
    }
    let proxy = app.default_proxy()?;
    let proxy = proxy.as_deref();
    let universe_id = app.api.universe(place_id, proxy).await?;
    let (name, icon) = tokio::join!(app.api.game(universe_id, proxy), app.api.game_icon(universe_id, proxy));
    Ok(Game { place_id, universe_id, name: name?.1, icon, ..Game::default() })
}

/// The name and icon behind what was typed. `None` when it isn't a plain game (a player, a share link).
#[tauri::command]
pub async fn game_info(app: S<'_>, game: String) -> Result<Option<Game>> {
    match target::parse(&game, "")? {
        Target::Place { place_id } | Target::Server { place_id, .. } | Target::Private { place_id, .. } => look_up(&app, place_id).await.map(Some),
        _ => Ok(None),
    }
}

#[tauri::command]
pub async fn servers(app: S<'_>, place_id: i64, fullest_first: bool, cursor: Option<String>) -> Result<ServerPage> {
    app.api.servers(place_id, fullest_first, cursor.as_deref(), app.default_proxy()?.as_deref()).await
}

#[tauri::command]
pub async fn favorite_game(app: S<'_>, place_id: i64, favorite: bool) -> Result<()> {
    let game = look_up(&app, place_id).await?;
    app.edit_settings(|s| match s.games.iter_mut().find(|g| g.place_id == place_id) {
        Some(g) => g.favorite = favorite,
        None => s.games.insert(0, Game { favorite, ..game }),
    })
}

#[tauri::command]
pub fn forget_game(app: S, place_id: i64) -> Result<()> {
    app.edit_settings(|s| s.games.retain(|g| g.place_id != place_id))
}

async fn remember_game(app: &App, place_id: i64) {
    let game = look_up(app, place_id).await.unwrap_or(Game { place_id, ..Game::default() });
    let _ = app.edit_settings(|s| {
        let favorite = s.games.iter().any(|g| g.place_id == place_id && g.favorite);
        s.games.retain(|g| g.place_id != place_id);
        s.games.insert(0, Game { favorite, last_played: now(), ..game });
        let mut others = 0;
        s.games.retain(|g| {
            others += usize::from(!g.favorite);
            g.favorite || others <= GAMES_KEPT
        });
    });
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase", tag = "kind")]
enum LaunchEvent {
    Starting { id: i64, index: usize, total: usize },
    Started { id: i64 },
    Failed { id: i64, error: Error },
    Waiting { seconds: u32 },
    Done { started: usize, failed: usize },
}

async fn launch_one(app: &App, id: i64, target: &Target) -> Result<()> {
    let s = app.session(id)?;
    let target = match target {
        Target::Share { code, kind } => app.api.resolve_share(&s, code, kind).await?,
        Target::Username(name) => Target::Follow { user_id: app.api.user_id(name, s.proxy.as_deref()).await? },
        t => t.clone(),
    };
    let install = roblox::find();
    if !install.view().installed {
        return Err(Error::new("robloxMissing"));
    }
    let ticket = match app.api.ticket(&s).await {
        Ok(t) => t,
        Err(e) => {
            if e.code == "cookieExpired" {
                let _ = app.edit_account(id, |a| a.status = Status::Expired);
            }
            return Err(e);
        }
    };
    let settings = app.settings();
    if settings.perf.enabled {
        // Slower graphics settings are no reason not to play.
        if let Err(e) = apply_perf(app) {
            let _ = app.handle.emit("notice", e);
        }
    }
    let tracker = app.read(|v| v.accounts.iter().find(|a| a.id == id).map(|a| a.browser_tracker))?.filter(|t| *t > 0).unwrap_or_else(tracker);
    let link = target::player_link(&ticket, &target, tracker, Uuid::new_v4(), now())?;
    let priority = if settings.perf.enabled { settings.perf.priority } else { Default::default() };
    install.start(&link, priority)?;
    app.edit_account(id, |a| {
        a.last_used = Some(now());
        a.status = Status::Ok;
    })
}

/// Starts the accounts one after another. Whether they can run side by side is up to the user's own multi-instance tool.
#[tauri::command]
pub async fn launch(app: S<'_>, ids: Vec<i64>, game: String, job: String) -> Result<()> {
    let target = target::parse(&game, &job)?;
    if ids.is_empty() {
        return Err(Error::new("noAccounts"));
    }
    if app.launching.swap(true, Ordering::AcqRel) {
        return Err(Error::new("alreadyLaunching"));
    }
    app.stop.store(false, Ordering::Release);
    let app = app.inner().clone();
    tauri::async_runtime::spawn(async move {
        let say = |e: LaunchEvent| drop(app.handle.emit("launch", e));
        let (total, mut started, mut failed) = (ids.len(), 0, 0);
        for (index, id) in ids.into_iter().enumerate() {
            if app.stop.load(Ordering::Acquire) {
                break;
            }
            say(LaunchEvent::Starting { id, index, total });
            match launch_one(&app, id, &target).await {
                Ok(()) => {
                    started += 1;
                    say(LaunchEvent::Started { id });
                }
                Err(error) => {
                    failed += 1;
                    say(LaunchEvent::Failed { id, error });
                }
            }
            if index + 1 < total {
                for left in (1..=app.settings().launch_delay).rev() {
                    if app.stop.load(Ordering::Acquire) {
                        break;
                    }
                    say(LaunchEvent::Waiting { seconds: left });
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
        app.launching.store(false, Ordering::Release);
        say(LaunchEvent::Done { started, failed });
        if let (true, Target::Place { place_id } | Target::Server { place_id, .. } | Target::Private { place_id, .. }) = (started > 0, &target) {
            remember_game(&app, *place_id).await;
        }
    });
    Ok(())
}

#[tauri::command]
pub fn stop_launch(app: S) {
    app.stop.store(true, Ordering::Release);
}
