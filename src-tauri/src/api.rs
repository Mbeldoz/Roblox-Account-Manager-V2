//! Roblox's web API. Every call names the proxy it goes through; a proxy that fails is an error, never a direct retry.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{COOKIE, HeaderMap, HeaderValue, ORIGIN, REFERER, SET_COOKIE};
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::target::{Target, encode};

pub const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";
const COOKIE_MARK: &str = "_|WARNING:-DO-NOT-SHARE-THIS.";

#[derive(Clone)]
pub struct Session {
    pub id: i64,
    pub cookie: String,
    pub proxy: Option<String>,
}

type RotationSink = Arc<dyn Fn(i64, &str) + Send + Sync>;

pub struct Api {
    clients: Mutex<HashMap<Option<String>, reqwest::Client>>,
    csrf: Mutex<HashMap<i64, String>>,
    on_rotate: RotationSink,
    /// Tests send every host here; so does `RAM2_FAKE_API` in debug builds.
    base: Option<String>,
}

struct Reply {
    headers: HeaderMap,
    body: Vec<u8>,
    rotated: Option<String>,
}

impl Reply {
    fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_slice(&self.body).map_err(|_| Error::with("roblox", "unexpected answer"))
    }
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub display_name: String,
}

#[derive(Deserialize)]
struct Data<T> {
    data: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Thumb {
    target_id: i64,
    image_url: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    #[serde(default)]
    pub playing: u32,
    #[serde(default)]
    pub max_players: u32,
    pub fps: Option<f64>,
    pub ping: Option<f64>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerPage {
    pub servers: Vec<Server>,
    pub next: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ShareData {
    status: Option<String>,
    place_id: Option<i64>,
    universe_id: Option<i64>,
    link_code: Option<String>,
    instance_id: Option<String>,
    user_id: Option<i64>,
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Api {
    pub fn new(on_rotate: RotationSink) -> Self {
        Self { clients: Mutex::default(), csrf: Mutex::default(), on_rotate, base: if cfg!(debug_assertions) { std::env::var("RAM2_FAKE_API").ok() } else { None } }
    }

    fn client(&self, proxy: Option<&str>) -> Result<reqwest::Client> {
        let key = proxy.map(str::to_owned);
        if let Some(c) = locked(&self.clients).get(&key) {
            return Ok(c.clone());
        }
        let mut b = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(25));
        if let Some(url) = proxy {
            // socks5h: the proxy resolves names too, so this PC sends no DNS query for Roblox.
            let url = url.replacen("socks5://", "socks5h://", 1);
            b = b.proxy(reqwest::Proxy::all(url).map_err(|_| Error::new("proxyFailed"))?);
        }
        let c = b.build().map_err(|e| Error::with("internal", e.without_url()))?;
        locked(&self.clients).insert(key, c.clone());
        Ok(c)
    }

    async fn call(&self, method: Method, url: &str, body: Option<Value>, session: Option<&Session>, proxy: Option<&str>) -> Result<Reply> {
        let http = self.client(proxy)?;
        let account = session.map_or(0, |s| s.id);
        let url = match &self.base {
            Some(base) => format!("{base}/{}", url.trim_start_matches("https://")),
            None => url.to_owned(),
        };
        let mut cookie = session.map(|s| s.cookie.clone());
        let mut rotated = None;
        let mut csrf_retried = false;
        loop {
            let mut req = http.request(method.clone(), &url).header(REFERER, "https://www.roblox.com/").header(ORIGIN, "https://www.roblox.com");
            if let Some(c) = &cookie {
                let mut v = HeaderValue::from_str(&format!(".ROBLOSECURITY={c}")).map_err(|_| Error::new("badCookie"))?;
                v.set_sensitive(true);
                req = req.header(COOKIE, v);
            }
            if method != Method::GET {
                if let Some(token) = locked(&self.csrf).get(&account) {
                    req = req.header("x-csrf-token", token);
                }
                req = req.json(body.as_ref().unwrap_or(&json!({})));
            }
            let resp = req.send().await.map_err(|e| network(&e, proxy))?;
            let (status, headers) = (resp.status(), resp.headers().clone());
            // Roblox may hand out a new cookie at any time; losing it would sign the account out.
            if let Some(new) = new_cookie(&headers).filter(|n| cookie.as_ref().is_some_and(|c| c != n)) {
                if account != 0 {
                    (self.on_rotate)(account, &new);
                }
                cookie = Some(new.clone());
                rotated = Some(new);
            }
            let bytes = resp.bytes().await.map_err(|e| network(&e, proxy))?.to_vec();
            if status.is_success() {
                return Ok(Reply { headers, body: bytes, rotated });
            }
            let challenge = headers.contains_key("rblx-challenge-id");
            if status == StatusCode::FORBIDDEN
                && !csrf_retried
                && !challenge
                && let Some(token) = headers.get("x-csrf-token").and_then(|v| v.to_str().ok())
            {
                locked(&self.csrf).insert(account, token.to_owned());
                csrf_retried = true;
                continue;
            }
            return Err(match status {
                StatusCode::UNAUTHORIZED => Error::new("cookieExpired"),
                StatusCode::TOO_MANY_REQUESTS => Error::new("rateLimited"),
                StatusCode::PROXY_AUTHENTICATION_REQUIRED => Error::new("proxyFailed"),
                StatusCode::FORBIDDEN if challenge => Error::new("challenge"),
                StatusCode::FORBIDDEN if String::from_utf8_lossy(&bytes).contains("User is moderated") => Error::new("moderated"),
                s => Error::with("roblox", format!("HTTP {}", s.as_u16())),
            });
        }
    }

    async fn get(&self, url: &str, session: Option<&Session>, proxy: Option<&str>) -> Result<Reply> {
        self.call(Method::GET, url, None, session, proxy).await
    }

    async fn signed(&self, method: Method, url: &str, body: Option<Value>, s: &Session) -> Result<Reply> {
        self.call(method, url, body, Some(s), s.proxy.as_deref()).await
    }

    /// Whose cookie this is. Also returns a newer cookie, when Roblox answered with one.
    pub async fn whoami(&self, s: &Session) -> Result<(User, Option<String>)> {
        let r = self.signed(Method::GET, "https://users.roblox.com/v1/users/authenticated", None, s).await?;
        Ok((r.json()?, r.rotated))
    }

    /// Ends this session and returns the one that replaces it.
    pub async fn refresh(&self, s: &Session) -> Result<String> {
        self.reissue("https://auth.roblox.com/v1/session/refresh", s).await
    }

    /// Ends every session of the account and returns a new one.
    pub async fn sign_out_others(&self, s: &Session) -> Result<String> {
        self.reissue("https://auth.roblox.com/v2/logoutfromallsessionsandreauthenticate", s).await
    }

    async fn reissue(&self, url: &str, s: &Session) -> Result<String> {
        self.signed(Method::POST, url, None, s).await?.rotated.ok_or(Error::new("noNewCookie"))
    }

    /// The one-time ticket the Roblox client signs in with.
    pub async fn ticket(&self, s: &Session) -> Result<String> {
        // The website sends an assertion along; without one Roblox still answers.
        let assertion = match self.signed(Method::GET, "https://auth.roblox.com/v1/client-assertion/", None, s).await {
            Ok(r) => r.json::<Value>().ok(),
            Err(e) if e.code == "cookieExpired" || e.code == "proxyFailed" => return Err(e),
            Err(_) => None,
        };
        let r = self.signed(Method::POST, "https://auth.roblox.com/v1/authentication-ticket/", assertion, s).await?;
        let ticket = r.headers.get("rbx-authentication-ticket").and_then(|v| v.to_str().ok());
        ticket.filter(|t| !t.is_empty()).map(str::to_owned).ok_or(Error::with("roblox", "no ticket"))
    }

    pub async fn resolve_share(&self, s: &Session, code: &str, kind: &str) -> Result<Target> {
        let body = json!({ "linkId": code, "linkType": kind });
        let r = self.signed(Method::POST, "https://apis.roblox.com/sharelinks/v1/resolve-link", Some(body), s).await?;
        let all: HashMap<String, Value> = r.json()?;
        let gone = || Error::new("shareLinkGone");
        let data = all.into_values().find(Value::is_object).ok_or_else(gone)?;
        let d: ShareData = serde_json::from_value(data).map_err(|_| gone())?;
        if d.status.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("invalid")) {
            return Err(gone());
        }
        if let (Some(user_id), None, None) = (d.user_id, d.place_id, d.universe_id) {
            return Ok(Target::Follow { user_id });
        }
        let place_id = match (d.place_id, d.universe_id) {
            (Some(p), _) => p,
            (None, Some(u)) => self.game(u, s.proxy.as_deref()).await?.0,
            _ => return Err(gone()),
        };
        Ok(match (d.link_code, d.instance_id) {
            (Some(code), _) if !code.is_empty() => Target::Private { place_id, link_code: Some(code), access_code: None },
            // An expired invite still names the game, but its server is gone.
            (_, Some(job_id)) if !job_id.is_empty() && d.status.as_deref().is_none_or(|s| s.eq_ignore_ascii_case("valid")) => {
                Target::Server { place_id, job_id }
            }
            _ => Target::Place { place_id },
        })
    }

    pub async fn user_id(&self, name: &str, proxy: Option<&str>) -> Result<i64> {
        let body = json!({ "usernames": [name], "excludeBannedUsers": true });
        let r = self.call(Method::POST, "https://users.roblox.com/v1/usernames/users", Some(body), None, proxy).await?;
        r.json::<Data<User>>()?.data.first().map(|u| u.id).ok_or(Error::with("noSuchUser", name))
    }

    /// Head shots by user ID. Ones Roblox is still drawing are left out.
    pub async fn avatars(&self, ids: &[i64], proxy: Option<&str>) -> Result<HashMap<i64, String>> {
        let mut out = HashMap::new();
        for chunk in ids.chunks(100) {
            let ids = chunk.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            let url = format!("https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={ids}&size=150x150&format=Png&isCircular=false");
            out.extend(thumbs(&self.get(&url, None, proxy).await?)?);
        }
        Ok(out)
    }

    pub async fn universe(&self, place_id: i64, proxy: Option<&str>) -> Result<i64> {
        let r = self.get(&format!("https://apis.roblox.com/universes/v1/places/{place_id}/universe"), None, proxy).await?;
        r.json::<Value>()?["universeId"].as_i64().ok_or(Error::new("noSuchGame"))
    }

    /// The start place and name of a game.
    pub async fn game(&self, universe_id: i64, proxy: Option<&str>) -> Result<(i64, String)> {
        let r = self.get(&format!("https://games.roblox.com/v1/games?universeIds={universe_id}"), None, proxy).await?;
        let v: Value = r.json()?;
        let g = &v["data"][0];
        Ok((g["rootPlaceId"].as_i64().ok_or(Error::new("noSuchGame"))?, g["name"].as_str().unwrap_or_default().to_owned()))
    }

    pub async fn game_icon(&self, universe_id: i64, proxy: Option<&str>) -> Option<String> {
        let url = format!("https://thumbnails.roblox.com/v1/games/icons?universeIds={universe_id}&returnPolicy=PlaceHolder&size=150x150&format=Png&isCircular=false");
        thumbs(&self.get(&url, None, proxy).await.ok()?).ok()?.remove(&universe_id)
    }

    pub async fn servers(&self, place_id: i64, fullest_first: bool, cursor: Option<&str>, proxy: Option<&str>) -> Result<ServerPage> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            next_page_cursor: Option<String>,
            #[serde(default)]
            data: Vec<Server>,
        }
        let order = if fullest_first { "OccupancyDesc" } else { "OccupancyAsc" };
        let mut url = format!("https://games.roblox.com/v2/games/{place_id}/servers/Public?orderBy={order}&excludeFullGames=true&limit=100");
        if let Some(c) = cursor {
            url += &format!("&cursor={}", encode(c));
        }
        let p: Page = self.get(&url, None, proxy).await?.json()?;
        Ok(ServerPage { servers: p.data, next: p.next_page_cursor.filter(|c| !c.is_empty()) })
    }

    /// One cookie-free request through the proxy; answers how long it took.
    pub async fn ping(&self, proxy: Option<&str>) -> Result<u64> {
        let start = std::time::Instant::now();
        self.get("https://users.roblox.com/v1/users/1", None, proxy).await?;
        Ok(start.elapsed().as_millis() as u64)
    }
}

fn thumbs(r: &Reply) -> Result<impl Iterator<Item = (i64, String)> + use<>> {
    #[derive(Deserialize)]
    struct Page {
        data: Vec<Thumb>,
    }
    let list = r.json::<Page>()?.data;
    Ok(list.into_iter().filter_map(|t| Some((t.target_id, t.image_url.filter(|u| u.starts_with("https://"))?))))
}

trait Remove {
    fn remove(self, id: &i64) -> Option<String>;
}
impl<I: Iterator<Item = (i64, String)>> Remove for I {
    fn remove(mut self, id: &i64) -> Option<String> {
        self.find(|(i, _)| i == id).map(|(_, u)| u)
    }
}

fn network(e: &reqwest::Error, proxy: Option<&str>) -> Error {
    // No detail: the error text could name the proxy's login.
    match (proxy, e.is_timeout()) {
        (Some(_), _) => Error::new("proxyFailed"),
        (None, true) => Error::new("timeout"),
        (None, false) => Error::new("offline"),
    }
}

fn new_cookie(h: &HeaderMap) -> Option<String> {
    let values = h.get_all(SET_COOKIE).iter().filter_map(|v| v.to_str().ok());
    let cookies = values.filter_map(|v| v.split(';').next()?.trim().strip_prefix(".ROBLOSECURITY="));
    cookies.filter(|v| v.starts_with(COOKIE_MARK)).last().map(str::to_owned)
}

#[derive(Debug, PartialEq)]
pub struct Found {
    pub cookie: String,
    /// Empty when the line has none.
    pub password: String,
}

/// Finds every cookie in pasted text, whatever surrounds them, and the password in `username:password:cookie` lines.
pub fn find_cookies(text: &str) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for (at, _) in text.match_indices(COOKIE_MARK) {
        let part = &text[at + COOKIE_MARK.len()..];
        // Not past the next cookie, should this one be cut short.
        let part = part.split(COOKIE_MARK).next().unwrap_or(part);
        let end = part.find("|_").map(|i| i + 2).unwrap_or(0);
        let tail: String = part[end..].chars().take_while(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
        // Text runs straight on into the next cookie when they are joined with "_"; that never happens with one per line.
        if tail.len() >= 20 {
            let cookie = format!("{COOKIE_MARK}{}{tail}", &part[..end]);
            if !out.iter().any(|f| f.cookie == cookie) {
                let before = text[..at].rsplit(['\n', '\r']).next().unwrap_or_default();
                out.push(Found { cookie, password: password_in(before).unwrap_or_default().to_owned() });
            }
        }
    }
    out
}

/// The password in `username:password:`. Other text before a cookie has none.
fn password_in(before: &str) -> Option<&str> {
    let (user, password) = before.strip_suffix(':')?.split_once(':')?;
    let user = user.trim();
    let name = (3..=20).contains(&user.len()) && user.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    (name || user.contains('@')).then_some(password)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const WARN: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--Sharing-this-will-allow-someone-to-log-in-as-you-and-to-steal-your-ROBUX-and-items.|_";

    /// Serves the given answers in order and records each request.
    async fn serve(answers: Vec<&'static str>) -> (String, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let seen: Arc<Mutex<Vec<String>>> = Arc::default();
        let log = seen.clone();
        tokio::spawn(async move {
            for a in answers {
                let (mut s, _) = l.accept().await.unwrap();
                let (mut buf, mut n) = (vec![0; 16384], 0);
                loop {
                    n += s.read(&mut buf[n..]).await.unwrap();
                    let text = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                    if let Some(i) = text.find("\r\n\r\n") {
                        let len = text.split("content-length: ").nth(1).and_then(|l| l.split("\r\n").next()?.parse().ok()).unwrap_or(0);
                        if n >= i + 4 + len {
                            break;
                        }
                    }
                }
                locked(&log).push(String::from_utf8_lossy(&buf[..n]).into_owned());
                s.write_all(a.as_bytes()).await.unwrap();
            }
        });
        (base, seen)
    }

    fn api(base: &str) -> (Api, Arc<Mutex<Vec<(i64, String)>>>) {
        let rotated: Arc<Mutex<Vec<(i64, String)>>> = Arc::default();
        let sink = rotated.clone();
        let mut api = Api::new(Arc::new(move |id, c| locked(&sink).push((id, c.into()))));
        api.base = Some(base.into());
        (api, rotated)
    }

    fn session(proxy: Option<String>) -> Session {
        Session { id: 7, cookie: format!("{WARN}OLD"), proxy }
    }

    #[tokio::test]
    async fn ticket_retries_once_with_the_csrf_token() {
        let (base, seen) = serve(vec![
            "HTTP/1.1 200 OK\r\ncontent-length: 23\r\nconnection: close\r\n\r\n{\"clientAssertion\":\"x\"}",
            "HTTP/1.1 403 Forbidden\r\nx-csrf-token: TOK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
            "HTTP/1.1 200 OK\r\nrbx-authentication-ticket: TICKET\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
        ])
        .await;
        assert_eq!(api(&base).0.ticket(&session(None)).await.unwrap(), "TICKET");
        let seen = locked(&seen);
        assert!(!seen[1].contains("x-csrf-token"));
        assert!(seen[2].contains("x-csrf-token: TOK") && seen[2].contains("clientAssertion") && seen[2].contains("OLD"));
    }

    #[tokio::test]
    async fn a_new_cookie_is_reported() {
        let (base, _) = serve(vec![
            "HTTP/1.1 200 OK\r\nset-cookie: .ROBLOSECURITY=_|WARNING:-DO-NOT-SHARE-THIS.--x|_NEW; domain=.roblox.com; path=/\r\ncontent-length: 40\r\nconnection: close\r\n\r\n{\"id\":7,\"name\":\"bob\",\"displayName\":\"B\"}\n",
        ])
        .await;
        let (api, rotated) = api(&base);
        let (user, new) = api.whoami(&session(None)).await.unwrap();
        assert_eq!((user.id, user.name.as_str()), (7, "bob"));
        assert_eq!(new.unwrap(), "_|WARNING:-DO-NOT-SHARE-THIS.--x|_NEW");
        assert_eq!(locked(&rotated)[0].0, 7);
    }

    #[tokio::test]
    async fn expired_cookie() {
        let (base, _) = serve(vec!["HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"]).await;
        assert_eq!(api(&base).0.whoami(&session(None)).await.unwrap_err().code, "cookieExpired");
    }

    #[tokio::test]
    async fn requests_go_through_the_proxy_with_its_login() {
        let (proxy, seen) = serve(vec!["HTTP/1.1 200 OK\r\ncontent-length: 21\r\nconnection: close\r\n\r\n{\"id\":7,\"name\":\"bob\"}"]).await;
        let proxy = proxy.replace("http://", "http://user:pw@");
        // Nothing listens at the base address: only the proxy can answer.
        let (api, _) = api("http://roblox.invalid");
        assert_eq!(api.whoami(&session(Some(proxy))).await.unwrap().0.id, 7);
        let seen = locked(&seen);
        assert!(seen[0].starts_with("GET http://roblox.invalid/users.roblox.com/v1/users/authenticated"), "{}", seen[0]);
        assert!(seen[0].to_ascii_lowercase().contains("proxy-authorization: basic dxnlcjpwdw=="), "{}", seen[0]);
    }

    #[tokio::test]
    async fn a_dead_proxy_never_falls_back_to_a_direct_connection() {
        let (base, seen) = serve(vec!["HTTP/1.1 200 OK\r\ncontent-length: 21\r\nconnection: close\r\n\r\n{\"id\":7,\"name\":\"bob\"}"]).await;
        for dead in ["http://127.0.0.1:1", "socks5://127.0.0.1:1"] {
            assert_eq!(api(&base).0.whoami(&session(Some(dead.into()))).await.unwrap_err().code, "proxyFailed");
        }
        assert!(locked(&seen).is_empty(), "Roblox was reached without the proxy");
    }

    #[test]
    fn reads_the_three_line_formats() {
        let c = |x: &str| format!("{WARN}CAEaAhAB.{}", x.repeat(60));
        let text = format!("bob:pa:ss|_w%rd:{}\r\nalice:{}\r\n{}", c("A"), c("B"), c("C"));
        let found = |x: &str, p: &str| Found { cookie: c(x), password: p.into() };
        assert_eq!(find_cookies(&text), [found("A", "pa:ss|_w%rd"), found("B", ""), found("C", "")]);
        let junk = format!("{{\"a\":\"b\",\"cookie\":\"{}\"}}\n1. x:y:{}", c("A"), c("B"));
        assert_eq!(find_cookies(&junk), [found("A", ""), found("B", "")]);
    }

    #[test]
    fn finds_cookies_in_pasted_text() {
        let (a, b) = (format!("{WARN}{}", "A".repeat(40)), format!("{WARN}{}", "B1_-.".repeat(8)));
        let text = format!("user1:pass:{a}\n\n.ROBLOSECURITY={b}; path=/\n{a}\n");
        assert_eq!(find_cookies(&text).into_iter().map(|f| f.cookie).collect::<Vec<_>>(), [a, b]);
        assert!(find_cookies("nothing here").is_empty());
        assert!(find_cookies(&format!("{WARN}short")).is_empty());
    }
}
