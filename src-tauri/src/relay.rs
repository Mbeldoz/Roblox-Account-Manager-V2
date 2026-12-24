//! A tunnel on this computer that Roblox windows use as their proxy. It signs in to the real one,
//! because Chromium can't sign in to SOCKS5 proxies and WebView windows refuse HTTPS ones.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::error::{Error, Result};
use crate::proxy::{self, Parts};

pub const USER: &str = "ram2";
const DIAL_TIME: Duration = Duration::from_secs(20);
const MAX_HEAD: usize = 16 * 1024;

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

#[derive(Clone)]
pub struct Relay {
    pub address: String,
    /// Keeps other programs on this computer from using the proxy.
    pub password: String,
}

/// One relay per proxy for as long as the app runs, so a reopened window finds the same address.
pub async fn to(url: &str) -> Result<Relay> {
    static RUNNING: Mutex<Option<HashMap<String, Relay>>> = Mutex::const_new(None);
    let mut running = RUNNING.lock().await;
    let running = running.get_or_insert_default();
    if let Some(r) = running.get(url) {
        return Ok(r.clone());
    }
    let r = start(url).await?;
    running.insert(url.to_owned(), r.clone());
    Ok(r)
}

async fn start(url: &str) -> Result<Relay> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let relay = Relay { address: listener.local_addr()?.to_string(), password: Uuid::new_v4().simple().to_string() };
    // Development builds elsewhere have no way to answer a proxy's login prompt.
    let login = cfg!(any(windows, test)).then(|| basic(USER, &relay.password));
    let shared = Arc::new((proxy::parts(url), login));
    tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((client, _)) => {
                    let shared = shared.clone();
                    tokio::spawn(async move { serve(client, &shared.0, shared.1.as_deref()).await });
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    });
    Ok(relay)
}

fn basic(user: &str, password: &str) -> String {
    format!("Basic {}", BASE64_STANDARD.encode(format!("{user}:{password}")))
}

async fn serve(mut client: TcpStream, upstream: &Parts, login: Option<&str>) -> std::io::Result<()> {
    let head = head(&mut client).await?;
    let mut lines = head.lines();
    let mut request = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (request.next().unwrap_or_default(), request.next().unwrap_or_default());
    let given = lines.filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("proxy-authorization")).map(|(_, v)| v.trim());
    let refuse = |status: &str| format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
    if login.is_some() && given != login {
        return client.write_all(refuse("407 Proxy Authentication Required\r\nproxy-authenticate: Basic realm=\"ram2\"").as_bytes()).await;
    }
    // Roblox is HTTPS only.
    if method != "CONNECT" {
        return client.write_all(refuse("405 Method Not Allowed").as_bytes()).await;
    }
    match tokio::time::timeout(DIAL_TIME, dial(upstream, target)).await {
        Ok(Ok(mut server)) => {
            client.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await?;
            copy_bidirectional(&mut client, &mut server).await.map(drop)
        }
        // Never a direct connection.
        _ => client.write_all(refuse("502 Bad Gateway").as_bytes()).await,
    }
}

/// Reads up to the blank line and not a byte further: what follows belongs to the tunnel.
async fn head(s: &mut (impl AsyncRead + Unpin)) -> std::io::Result<String> {
    let mut out = Vec::new();
    while !out.ends_with(b"\r\n\r\n") {
        if out.len() == MAX_HEAD {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        out.push(s.read_u8().await?);
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// A tunnel to `target` (`host:port`) through the proxy.
async fn dial(p: &Parts, target: &str) -> Result<Box<dyn Stream>> {
    let tcp = TcpStream::connect(&p.address).await?;
    let _ = tcp.set_nodelay(true);
    let mut s: Box<dyn Stream> = if p.scheme == "https" {
        let host = p.address.rsplit_once(':').map_or(p.address.as_str(), |(h, _)| h).trim_matches(['[', ']']);
        let tls = native_tls::TlsConnector::new().map_err(|e| Error::with("proxyFailed", e))?;
        Box::new(tokio_native_tls::TlsConnector::from(tls).connect(host, tcp).await.map_err(|e| Error::with("proxyFailed", e))?)
    } else {
        Box::new(tcp)
    };
    if p.scheme == "socks5" {
        socks5(&mut s, p, target).await?;
    } else {
        let login = if p.user.is_empty() { String::new() } else { format!("Proxy-Authorization: {}\r\n", basic(&p.user, &p.password)) };
        s.write_all(format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n{login}\r\n").as_bytes()).await?;
        s.flush().await?;
        let answer = head(&mut s).await?;
        if !answer.split(' ').nth(1).is_some_and(|code| code.starts_with('2')) {
            return Err(Error::new("proxyFailed"));
        }
    }
    Ok(s)
}

/// RFC 1928 and 1929. The proxy looks up the name, so this computer's DNS never sees it.
async fn socks5(s: &mut Box<dyn Stream>, p: &Parts, target: &str) -> Result<()> {
    let bad = || Error::new("proxyFailed");
    let short = |b: &str| u8::try_from(b.len()).map_err(|_| bad());
    let (host, port) = target.rsplit_once(':').ok_or_else(bad)?;
    let port: u16 = port.parse().map_err(|_| bad())?;

    let method = if p.user.is_empty() { 0 } else { 2 };
    s.write_all(&[5, 1, method]).await?;
    if [s.read_u8().await?, s.read_u8().await?] != [5, method] {
        return Err(bad());
    }
    if method == 2 {
        let login = [&[1, short(&p.user)?], p.user.as_bytes(), &[short(&p.password)?], p.password.as_bytes()].concat();
        s.write_all(&login).await?;
        if [s.read_u8().await?, s.read_u8().await?][1] != 0 {
            return Err(bad());
        }
    }

    let mut ask = vec![5, 1, 0];
    match host.trim_matches(['[', ']']).parse() {
        Ok(IpAddr::V4(ip)) => ask.extend([&[1][..], &ip.octets()].concat()),
        Ok(IpAddr::V6(ip)) => ask.extend([&[4][..], &ip.octets()].concat()),
        Err(_) => ask.extend([&[3, short(host)?], host.as_bytes()].concat()),
    }
    ask.extend(port.to_be_bytes());
    s.write_all(&ask).await?;

    let mut answer = [0; 4];
    s.read_exact(&mut answer).await?;
    let address = match answer {
        [5, 0, _, 1] => 4,
        [5, 0, _, 4] => 16,
        [5, 0, _, 3] => s.read_u8().await?.into(),
        _ => return Err(bad()),
    };
    s.read_exact(&mut vec![0; address + 2]).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A proxy that takes one tunnel, wants `bob:p@ss`, and then echoes. Answers with the target it was asked for.
    async fn fake(scheme: &'static str) -> (String, tokio::task::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = proxy::parse(&format!("{scheme}://bob:p%40ss@{}", l.local_addr().unwrap())).unwrap();
        let task = tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let target = if scheme == "http" {
                let h = head(&mut s).await.unwrap();
                assert!(h.contains(&basic("bob", "p@ss")), "{h}");
                s.write_all(b"HTTP/1.1 200 OK\r\nx: y\r\n\r\n").await.unwrap();
                h.split(' ').nth(1).unwrap().to_owned()
            } else {
                let mut b = [0; 3];
                s.read_exact(&mut b).await.unwrap();
                assert_eq!(b, [5, 1, 2]);
                s.write_all(&[5, 2]).await.unwrap();
                let mut b = [0; 10];
                s.read_exact(&mut b).await.unwrap();
                assert_eq!(&b, b"\x01\x03bob\x04p@ss");
                s.write_all(&[1, 0]).await.unwrap();
                let mut b = [0; 5];
                s.read_exact(&mut b).await.unwrap();
                assert_eq!(b[..4], [5, 1, 0, 3]);
                let mut name = vec![0; b[4].into()];
                s.read_exact(&mut name).await.unwrap();
                let port = s.read_u16().await.unwrap();
                s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
                format!("{}:{port}", String::from_utf8(name).unwrap())
            };
            let (mut r, mut w) = s.split();
            tokio::io::copy(&mut r, &mut w).await.unwrap();
            target
        });
        (url, task)
    }

    async fn ask(relay: &Relay, login: &str) -> (String, TcpStream) {
        let mut c = TcpStream::connect(&relay.address).await.unwrap();
        c.write_all(format!("CONNECT www.roblox.com:443 HTTP/1.1\r\n{login}\r\n").as_bytes()).await.unwrap();
        (head(&mut c).await.unwrap(), c)
    }

    fn login(r: &Relay) -> String {
        format!("Proxy-Authorization: {}\r\n", basic(USER, &r.password))
    }

    #[tokio::test]
    async fn signs_in_and_passes_bytes_both_ways() {
        for scheme in ["http", "socks5"] {
            let (url, task) = fake(scheme).await;
            let relay = start(&url).await.unwrap();
            let (answer, mut c) = ask(&relay, &login(&relay)).await;
            assert!(answer.starts_with("HTTP/1.1 200"), "{scheme}: {answer}");
            c.write_all(b"hello").await.unwrap();
            let mut b = [0; 5];
            c.read_exact(&mut b).await.unwrap();
            assert_eq!(&b, b"hello");
            drop(c);
            assert_eq!(task.await.unwrap(), "www.roblox.com:443");
        }
    }

    #[tokio::test]
    async fn refuses_other_programs_and_dead_proxies() {
        let relay = start("socks5://127.0.0.1:1").await.unwrap();
        assert!(ask(&relay, "").await.0.starts_with("HTTP/1.1 407"));
        assert!(ask(&relay, &login(&relay)).await.0.starts_with("HTTP/1.1 502"));
    }
}
