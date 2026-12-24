//! Roblox's own pages in a window of ours: signing in, and browsing as an account.
//! These windows match no capability, so pages in them can't call the app.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use url::Url;

use crate::error::{Error, Result};
use crate::proxy;

const COOKIE: &str = ".ROBLOSECURITY";
const HOME: &str = "https://www.roblox.com/home";
const LOGIN: &str = "https://www.roblox.com/login";
const LOGIN_LABEL: &str = "roblox-login";
const LOGIN_TIME: Duration = Duration::from_secs(15 * 60);
const POLL: Duration = Duration::from_millis(600);

fn is_roblox(host: &str) -> bool {
    let h = host.trim_start_matches('.').to_ascii_lowercase();
    h == "roblox.com" || h.ends_with(".roblox.com")
}

fn allowed(url: &Url) -> bool {
    match url.scheme() {
        "https" => url.host_str().is_some_and(|h| is_roblox(h) || h == "accounts.google.com" || h == "appleid.apple.com"),
        // The website's Play button.
        "roblox-player" | "roblox" => true,
        "about" => url.as_str() == "about:blank",
        // WebKitGTK also asks about frames (captcha); WebView2 asks only about the page itself.
        _ => cfg!(not(windows)),
    }
}

/// Chromium can't sign in to a SOCKS proxy, and WebView windows take only HTTP and SOCKS5 ones.
fn check_proxy(url: &str) -> Result<()> {
    let p = proxy::parts(url);
    let ok = p.scheme == "http" || (p.scheme == "socks5" && p.user.is_empty());
    ok.then_some(()).ok_or(Error::new("proxyNoBrowser"))
}

/// WebView2 refuses two proxies in one profile folder, so each pair gets its own.
fn profile(data: &Path, name: &str, proxy: Option<&str>) -> PathBuf {
    let hash = Sha256::digest(proxy.unwrap_or_default().as_bytes());
    data.join("web").join(format!("{name}-{:02x}{:02x}{:02x}{:02x}", hash[0], hash[1], hash[2], hash[3]))
}

pub fn forget(data: &Path, account: i64) {
    let prefix = format!("{account}-");
    for e in std::fs::read_dir(data.join("web")).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

struct Page<'a> {
    label: &'a str,
    title: String,
    size: (f64, f64),
    profile: PathBuf,
    proxy: Option<&'a str>,
    cookie: Option<&'a str>,
    url: &'a str,
}

async fn open(app: &AppHandle, page: Page<'_>) -> Result<WebviewWindow> {
    let blank = "about:blank".parse().map_err(|_| Error::new("internal"))?;
    let (handle, label) = (app.clone(), page.label.to_owned());
    let mut b = WebviewWindowBuilder::new(app, page.label, WebviewUrl::External(blank))
        .title(page.title)
        .inner_size(page.size.0, page.size.1)
        .center()
        .data_directory(page.profile)
        .on_navigation(allowed)
        .on_new_window(move |url, _| {
            // One window per account: links that want a new tab open in place.
            if allowed(&url)
                && let Some(w) = handle.get_webview_window(&label)
            {
                let _ = w.navigate(url);
            }
            NewWindowResponse::Deny
        });
    if let Some(p) = page.proxy {
        check_proxy(p)?;
        let parts = proxy::parts(p);
        b = b.proxy_url(format!("{}://{}", parts.scheme, parts.address).parse().map_err(|_| Error::new("proxyNoBrowser"))?);
    }
    let window = b.build()?;
    if let Err(e) = prepare(&window, page.cookie, page.proxy).await {
        let _ = window.destroy();
        return Err(e);
    }
    window.navigate(page.url.parse().map_err(|_| Error::new("internal"))?)?;
    Ok(window)
}

// Blocks; must stay off the main thread.
fn read_cookie(w: &WebviewWindow) -> Option<String> {
    let all = w.cookies().ok()?;
    let c = all.into_iter().find(|c| c.name() == COOKIE && !c.value().is_empty() && c.domain().is_some_and(is_roblox))?;
    Some(c.value().to_owned())
}

/// Shows Roblox's sign-in page and answers with the cookie, or `cancelled` when the window is closed.
pub async fn sign_in(app: &AppHandle, data: &Path, title: String, proxy: Option<&str>) -> Result<String> {
    if let Some(w) = app.get_webview_window(LOGIN_LABEL) {
        let _ = w.set_focus();
        return Err(Error::new("loginOpen"));
    }
    let page = Page { label: LOGIN_LABEL, title, size: (500.0, 760.0), profile: profile(data, "login", proxy), proxy, cookie: None, url: LOGIN };
    let window = open(app, page).await?;
    let app = app.clone();
    let cookie = tauri::async_runtime::spawn_blocking(move || {
        let end = Instant::now() + LOGIN_TIME;
        while Instant::now() < end {
            std::thread::sleep(POLL);
            let Some(w) = app.get_webview_window(LOGIN_LABEL) else { return Err(Error::new("cancelled")) };
            if let Some(c) = read_cookie(&w) {
                return Ok(c);
            }
        }
        Err(Error::new("timeout"))
    })
    .await?;
    if cookie.as_ref().err().is_none_or(|e| e.code != "cancelled") {
        clear_cookie(&window).await;
        let _ = window.destroy();
    }
    cookie
}

/// Opens Roblox signed in as the account. `changed` hears of every new cookie Roblox gives the window.
pub async fn browse(
    app: &AppHandle,
    data: &Path,
    title: String,
    account: i64,
    cookie: String,
    proxy: Option<&str>,
    changed: impl Fn(String) + Send + 'static,
) -> Result<()> {
    let label = format!("roblox-{account}");
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.unminimize();
        w.set_focus()?;
        return Ok(());
    }
    let page = Page { label: &label, title, size: (1100.0, 780.0), profile: profile(data, &account.to_string(), proxy), proxy, cookie: Some(&cookie), url: HOME };
    let window = open(app, page).await?;
    let closing = Arc::new(AtomicBool::new(false));
    let flag = closing.clone();
    window.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            flag.store(true, Ordering::Release);
        }
    });
    let app = app.clone();
    std::thread::spawn(move || {
        let mut known = cookie;
        for tick in 1u32.. {
            std::thread::sleep(Duration::from_millis(250));
            let Some(w) = app.get_webview_window(&label) else { return };
            let last = closing.load(Ordering::Acquire);
            if last {
                let _ = w.hide();
            }
            if (last || tick.is_multiple_of(12))
                && let Some(new) = read_cookie(&w).filter(|c| *c != known)
            {
                known = new.clone();
                changed(new);
            }
            if last {
                // The session stays in the vault only, not in this window's profile.
                tauri::async_runtime::block_on(clear_cookie(&w));
                let _ = w.destroy();
                return;
            }
        }
    });
    Ok(())
}

pub fn close(app: &AppHandle, account: i64) {
    if let Some(w) = app.get_webview_window(&format!("roblox-{account}")) {
        let _ = w.close();
    }
}

/// Runs `f` on the main thread with the window's WebView2 and waits for it.
#[cfg(windows)]
async fn with_core(
    w: &WebviewWindow,
    f: impl FnOnce(&webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2) -> windows::core::Result<()> + Send + 'static,
) -> Result<()> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    w.with_webview(move |pv| {
        // SAFETY: a live controller, on the main thread.
        let r = unsafe { pv.controller().CoreWebView2() }.and_then(|core| f(&core));
        let _ = tx.send(r.map_err(|e| Error::with("internal", e)));
    })?;
    rx.await.map_err(|_| Error::new("cancelled"))?
}

#[cfg(windows)]
unsafe fn delete_cookie(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2) -> windows::core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use windows::core::{Interface, w};
    // SAFETY: the caller is on the main thread with a live interface.
    unsafe {
        let m = core.cast::<ICoreWebView2_2>()?.CookieManager()?;
        m.DeleteCookiesWithDomainAndPath(w!(".ROBLOSECURITY"), w!(".roblox.com"), w!("/"))?;
        m.DeleteCookies(w!(".ROBLOSECURITY"), w!("https://www.roblox.com/"))
    }
}

#[cfg(windows)]
async fn prepare(window: &WebviewWindow, cookie: Option<&str>, proxy: Option<&str>) -> Result<()> {
    use webview2_com::BasicAuthenticationRequestedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX, ICoreWebView2_2, ICoreWebView2_10};
    use windows::core::{HSTRING, Interface, PWSTR, w};

    let cookie = cookie.map(HSTRING::from);
    let login = proxy.map(proxy::parts).filter(|p| !p.user.is_empty());
    with_core(window, move |core| {
        // SAFETY: COM calls on the main thread on live interfaces; every string outlives its call.
        unsafe {
            delete_cookie(core)?;
            if let Some(cookie) = cookie {
                // WebView2's own manager keeps the dot of `.roblox.com`; Tauri's `set_cookie` drops it.
                let m = core.cast::<ICoreWebView2_2>()?.CookieManager()?;
                let c = m.CreateCookie(w!(".ROBLOSECURITY"), &cookie, w!(".roblox.com"), w!("/"))?;
                c.SetIsHttpOnly(true)?;
                c.SetIsSecure(true)?;
                c.SetSameSite(COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX)?;
                m.AddOrUpdateCookie(&c)?;
            }
            if let Some(login) = login {
                let tries = std::cell::Cell::new(0);
                let handler = BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    let uri = webview2_com::take_pwstr(uri);
                    let from = uri.split_once("://").map_or(uri.as_str(), |(_, r)| r).trim_end_matches('/');
                    // A website asking for a login must never get the proxy's.
                    if !from.eq_ignore_ascii_case(&login.address) {
                        return Ok(());
                    }
                    tries.set(tries.get() + 1);
                    if tries.get() > 5 {
                        return args.SetCancel(true);
                    }
                    let r = args.Response()?;
                    r.SetUserName(&HSTRING::from(login.user.as_str()))?;
                    r.SetPassword(&HSTRING::from(login.password.as_str()))
                }));
                core.cast::<ICoreWebView2_10>()?.add_BasicAuthenticationRequested(&handler, &mut Default::default())?;
            }
            Ok(())
        }
    })
    .await
}

#[cfg(windows)]
async fn clear_cookie(window: &WebviewWindow) {
    // SAFETY: `with_core` runs this on the main thread.
    let _ = with_core(window, |core| unsafe { delete_cookie(core) }).await;
}

#[cfg(not(windows))]
async fn prepare(window: &WebviewWindow, cookie: Option<&str>, _proxy: Option<&str>) -> Result<()> {
    use tauri::webview::Cookie;
    clear_cookie(window).await;
    if let Some(c) = cookie {
        let c = Cookie::build((COOKIE, c.to_owned())).domain(".roblox.com").path("/").secure(true).http_only(true).build();
        let w = window.clone();
        tauri::async_runtime::spawn_blocking(move || w.set_cookie(c)).await??;
    }
    Ok(())
}

#[cfg(not(windows))]
async fn clear_cookie(window: &WebviewWindow) {
    let w = window.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        for c in w.cookies().unwrap_or_default().into_iter().filter(|c| c.name() == COOKIE) {
            let _ = w.delete_cookie(c);
        }
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_on_roblox() {
        let ok = |u: &str| allowed(&u.parse().unwrap());
        for u in ["https://www.roblox.com/home", "https://roblox.com/", "about:blank", "roblox-player:1+x"] {
            assert!(ok(u), "{u}");
        }
        for u in ["https://evil.com/", "https://roblox.com.evil.com/", "https://evilroblox.com/", "https://www.roblox.com@evil.com/"] {
            assert!(!ok(u), "{u}");
        }
    }

    #[test]
    fn proxies_a_window_can_use() {
        assert!(check_proxy("http://u:p@h:1").is_ok() && check_proxy("socks5://h:1").is_ok());
        assert!(check_proxy("socks5://u:p@h:1").is_err() && check_proxy("https://h:1").is_err());
    }

    #[test]
    fn each_proxy_has_its_own_profile() {
        let p = |x| profile(Path::new("d"), "7", x);
        assert_ne!(p(None), p(Some("http://h:1")));
        assert!(p(None).file_name().unwrap().to_string_lossy().starts_with("7-"));
    }
}
