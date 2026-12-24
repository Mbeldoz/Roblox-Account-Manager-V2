use url::Url;

use crate::error::{Error, Result};
use crate::model::{Proxy, ProxyChoice, ProxyView};

/// Accepts `scheme://user:pass@host:port`, `user:pass@host:port`, `host:port` and `host:port:user:pass`.
/// No scheme means HTTP. The answer is always a full URL.
pub fn parse(line: &str) -> Result<String> {
    let bad = || Error::with("badProxy", line.split('@').next_back().unwrap_or_default());
    let line = line.trim();
    let (scheme, rest) = line.split_once("://").unwrap_or(("http", line));
    let scheme = match scheme.to_ascii_lowercase().as_str() {
        "http" => "http",
        "https" => "https",
        "socks5" | "socks5h" | "socks" => "socks5",
        _ => return Err(bad()),
    };
    let parts: Vec<&str> = rest.split(':').collect();
    let (address, login) = match (rest.rsplit_once('@'), parts.as_slice()) {
        (Some((login, address)), _) => (address.to_owned(), Some(login.split_once(':').unwrap_or((login, "")))),
        // The password may itself contain colons.
        (None, [host, port, user, _, ..]) => {
            let skip = host.len() + port.len() + user.len() + 3;
            (format!("{host}:{port}"), Some((*user, &rest[skip..])))
        }
        _ => (rest.to_owned(), None),
    };
    let (host, port) = address.trim_end_matches('/').rsplit_once(':').ok_or_else(bad)?;
    let port: u16 = port.parse().ok().filter(|p| *p > 0).ok_or_else(bad)?;
    if host.is_empty() || host.contains(['/', '?', '#', ' ']) {
        return Err(bad());
    }
    let mut url = Url::parse(&format!("{scheme}://{host}:{port}")).map_err(|_| bad())?;
    if let Some((user, pass)) = login.filter(|(u, _)| !u.is_empty()) {
        // Logins pasted as part of a URL may already be percent-encoded.
        url.set_username(&decode(user)).map_err(|_| bad())?;
        url.set_password(Some(&decode(pass)).filter(|p| !p.is_empty()).map(|p| p.as_str())).map_err(|_| bad())?;
    }
    // `Url` drops a scheme's default port from the text, and every proxy library then guesses its own.
    let login = match (url.username(), url.password()) {
        ("", _) => String::new(),
        (u, None) => format!("{u}@"),
        (u, Some(p)) => format!("{u}:{p}@"),
    };
    Ok(format!("{scheme}://{login}{}:{port}", url.host_str().ok_or_else(bad)?))
}

fn decode(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).filter(|h| b[i] == b'%' && h.iter().all(u8::is_ascii_hexdigit));
        match hex.and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()) {
            Some(c) => (out.push(c), i += 3).1,
            None => (out.push(b[i]), i += 1).1,
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

#[derive(Debug, PartialEq)]
pub struct Parts {
    pub scheme: String,
    pub address: String,
    pub user: String,
    pub password: String,
}

pub fn parts(url: &str) -> Parts {
    let (scheme, rest) = url.split_once("://").unwrap_or(("http", url));
    let (login, address) = rest.rsplit_once('@').unwrap_or(("", rest));
    let (user, password) = login.split_once(':').unwrap_or((login, ""));
    Parts { scheme: scheme.into(), address: address.into(), user: decode(user), password: decode(password) }
}

impl From<&Proxy> for ProxyView {
    fn from(p: &Proxy) -> Self {
        let parts = parts(&p.url);
        ProxyView {
            id: p.id.clone(),
            name: p.name.clone(),
            scheme: parts.scheme,
            address: parts.address,
            user: Some(parts.user).filter(|u| !u.is_empty()),
        }
    }
}

/// The URL a choice stands for. A proxy that no longer exists is an error, never a silent direct connection.
pub fn resolve(choice: &ProxyChoice, default: Option<&str>, proxies: &[Proxy]) -> Result<Option<String>> {
    let id = match choice {
        ProxyChoice::Direct => return Ok(None),
        ProxyChoice::Default => match default {
            None => return Ok(None),
            Some(id) => id,
        },
        ProxyChoice::Proxy(id) => id,
    };
    proxies.iter().find(|p| p.id == id).map(|p| Some(p.url.clone())).ok_or(Error::new("proxyMissing"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_usual_formats() {
        for (input, want) in [
            ("1.2.3.4:8080", "http://1.2.3.4:8080"),
            (" http://1.2.3.4:80/ ", "http://1.2.3.4:80"),
            ("1.2.3.4:8080:bob:s3cret", "http://bob:s3cret@1.2.3.4:8080"),
            ("1.2.3.4:8080:bob:a:b", "http://bob:a%3Ab@1.2.3.4:8080"),
            ("bob:s3cret@proxy.example.com:3128", "http://bob:s3cret@proxy.example.com:3128"),
            ("socks5://bob:p%40ss@h.io:1080", "socks5://bob:p%40ss@h.io:1080"),
            ("socks5h://h.io:1080", "socks5://h.io:1080"),
            ("https://h.io:443", "https://h.io:443"),
        ] {
            assert_eq!(parse(input).as_deref(), Ok(want), "{input}");
        }
        for bad in ["", "h.io", "h.io:0", "h.io:99999", "ftp://h.io:21", ":80", "a b:80"] {
            assert_eq!(parse(bad).unwrap_err().code, "badProxy", "{bad}");
        }
    }

    #[test]
    fn errors_never_show_the_password() {
        assert!(!format!("{:?}", parse("bob:s3cret@nohost")).contains("s3cret"));
    }

    #[test]
    fn splits_back() {
        let p = parts("http://bob:a%3Ab@1.2.3.4:80");
        assert_eq!((p.user.as_str(), p.password.as_str(), p.address.as_str()), ("bob", "a:b", "1.2.3.4:80"));
    }

    #[test]
    fn a_missing_proxy_is_never_a_direct_connection() {
        let list = [Proxy { id: "a".into(), name: "A".into(), url: "http://h:1".into() }];
        let by = |id: &str| ProxyChoice::Proxy(id.into());
        assert_eq!(resolve(&by("a"), None, &list), Ok(Some("http://h:1".into())));
        assert_eq!(resolve(&by("gone"), None, &list).unwrap_err().code, "proxyMissing");
        assert_eq!(resolve(&ProxyChoice::Default, Some("gone"), &list).unwrap_err().code, "proxyMissing");
        assert_eq!(resolve(&ProxyChoice::Default, Some("a"), &list), Ok(Some("http://h:1".into())));
        assert_eq!(resolve(&ProxyChoice::Direct, Some("a"), &list), Ok(None));
    }
}
