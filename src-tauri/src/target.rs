//! What the user typed in the game box, and the `roblox-player:` link it becomes.

use std::fmt::Write;

use url::Url;
use uuid::Uuid;

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Place { place_id: i64 },
    Server { place_id: i64, job_id: String },
    Private { place_id: i64, link_code: Option<String>, access_code: Option<String> },
    /// `roblox.com/share?code=…`: Roblox has to say what it points to.
    Share { code: String, kind: String },
    Username(String),
    Follow { user_id: i64 },
}

fn id(s: &str) -> Option<i64> {
    s.parse().ok().filter(|n| *n > 0)
}

pub fn parse(game: &str, job: &str) -> Result<Target> {
    let (game, job) = (game.trim(), job.trim());
    let bad = || Error::new("badTarget");
    let target = if let Some(name) = game.strip_prefix('@') {
        let ok = (3..=20).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        ok.then(|| Target::Username(name.into())).ok_or_else(bad)?
    } else if let Some(place_id) = id(game) {
        Target::Place { place_id }
    } else {
        link(game).ok_or_else(bad)?
    };
    if job.is_empty() {
        return Ok(target);
    }
    // Like the old app, the job box also takes a private server link.
    let Target::Place { place_id } = target else { return Err(Error::new("badJob")) };
    if Uuid::parse_str(job).is_ok() {
        return Ok(Target::Server { place_id, job_id: job.to_ascii_lowercase() });
    }
    match link(job) {
        Some(t @ (Target::Private { .. } | Target::Server { .. } | Target::Share { .. })) => Ok(t),
        _ => Err(Error::new("badJob")),
    }
}

fn link(s: &str) -> Option<Target> {
    let url = if s.contains("://") { Url::parse(s) } else { Url::parse(&format!("https://{s}")) }.ok()?;
    let q = |name: &str| url.query_pairs().find(|(k, v)| k.eq_ignore_ascii_case(name) && !v.is_empty()).map(|(_, v)| v.into_owned());
    let host = url.host_str()?.to_ascii_lowercase();
    let deep = url.scheme() == "roblox";
    if !deep && !(url.scheme() == "https" || url.scheme() == "http") {
        return None;
    }
    if !deep && host != "roblox.com" && !host.ends_with(".roblox.com") {
        return None;
    }
    let path: Vec<&str> = url.path_segments().into_iter().flatten().filter(|p| !p.is_empty()).collect();
    // Links may start with a language, like /id/games/….
    let path = if path.first().is_some_and(|p| p.len() == 2 || p.contains('-') && p.len() == 5) { &path[1..] } else { &path[..] };
    match path {
        ["share" | "share-links", ..] => return Some(Target::Share { code: q("code")?, kind: q("type")? }),
        ["users", user, ..] => return Some(Target::Follow { user_id: id(user)? }),
        _ => {}
    }
    let place_id = match path {
        ["games", "start", ..] => id(&q("placeId")?)?,
        ["games", place, ..] => id(place)?,
        _ if deep => id(&q("placeId")?)?,
        _ => return None,
    };
    if let Some(code) = q("privateServerLinkCode").or_else(|| q("linkCode")) {
        return Some(Target::Private { place_id, link_code: Some(code), access_code: None });
    }
    if let Some(code) = q("accessCode") {
        return Some(Target::Private { place_id, link_code: None, access_code: Some(code) });
    }
    Some(match q("gameInstanceId").or_else(|| q("gameId")).filter(|j| Uuid::parse_str(j).is_ok()) {
        Some(job_id) => Target::Server { place_id, job_id },
        None => Target::Place { place_id },
    })
}

// encodeURIComponent
pub fn encode(s: &str) -> String {
    s.bytes().fold(String::with_capacity(s.len()), |mut out, b| {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b.into());
        } else {
            let _ = write!(out, "%{b:02X}");
        }
        out
    })
}

/// The link the website itself opens. An empty `channel:` asks for the production client.
pub fn player_link(ticket: &str, target: &Target, tracker: i64, attempt: Uuid, now_ms: i64) -> Result<String> {
    let (request, params, origin) = match target {
        Target::Place { place_id } => ("RequestGame", format!("&placeId={place_id}&isPlayTogetherGame=false"), "PlayButton"),
        Target::Server { place_id, job_id } => {
            ("RequestGameJob", format!("&placeId={place_id}&gameId={job_id}&isPlayTogetherGame=false"), "JoinInstance")
        }
        Target::Private { place_id, link_code, access_code } => {
            let mut p = format!("&placeId={place_id}");
            for (name, code) in [("accessCode", access_code), ("linkCode", link_code)] {
                if let Some(code) = code {
                    let _ = write!(p, "&{name}={}", encode(code));
                }
            }
            ("RequestPrivateGame", p, "PlayButton")
        }
        Target::Follow { user_id } => ("RequestFollowUser", format!("&userId={user_id}"), "JoinUser"),
        Target::Share { .. } | Target::Username(_) => return Err(Error::new("badTarget")),
    };
    let launcher = format!(
        "https://www.roblox.com/Game/PlaceLauncher.ashx?request={request}&browserTrackerId={tracker}{params}&joinAttemptId={attempt}&joinAttemptOrigin={origin}"
    );
    Ok(format!(
        "roblox-player:1+launchmode:play+gameinfo:{}+launchtime:{now_ms}+placelauncherurl:{}+browsertrackerid:{tracker}+robloxLocale:en_us+gameLocale:en_us+channel:+LaunchExp:InApp",
        encode(ticket),
        encode(&launcher)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOB: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

    #[test]
    fn reads_links() {
        let private = |link: &str| Target::Private { place_id: 1818, link_code: Some(link.into()), access_code: None };
        for (game, job, want) in [
            ("1818", "", Target::Place { place_id: 1818 }),
            (" https://www.roblox.com/games/1818/Crossroads ", "", Target::Place { place_id: 1818 }),
            ("roblox.com/id/games/1818", "", Target::Place { place_id: 1818 }),
            ("https://www.roblox.com/games/1818/x?privateServerLinkCode=123", "", private("123")),
            ("1818", "https://www.roblox.com/games/1818/x?privateServerLinkCode=123", private("123")),
            ("1818", JOB, Target::Server { place_id: 1818, job_id: JOB.into() }),
            ("https://www.roblox.com/games/start?placeId=1818&gameInstanceId=aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee", "", Target::Server { place_id: 1818, job_id: JOB.into() }),
            ("roblox://experiences/start?placeId=1818", "", Target::Place { place_id: 1818 }),
            ("https://www.roblox.com/share?code=abc&type=Server", "", Target::Share { code: "abc".into(), kind: "Server".into() }),
            ("https://www.roblox.com/users/156/profile", "", Target::Follow { user_id: 156 }),
            ("@builderman", "", Target::Username("builderman".into())),
        ] {
            assert_eq!(parse(game, job), Ok(want), "{game} {job}");
        }
        for (game, job) in [("", ""), ("0", ""), ("https://evil.com/games/1", ""), ("https://roblox.com.evil.com/games/1", ""), ("@a", ""), ("1818", "nope"), ("@builderman", JOB), ("roblox-player:1+x", "")] {
            assert!(parse(game, job).is_err(), "{game} {job}");
        }
    }

    #[test]
    fn player_link_matches_the_website() {
        let attempt = Uuid::parse_str("11111111-2222-4333-8444-555555555555").unwrap();
        let link = player_link("T+1", &Target::Server { place_id: 1818, job_id: JOB.into() }, 99, attempt, 5).unwrap();
        assert_eq!(link, "roblox-player:1+launchmode:play+gameinfo:T%2B1+launchtime:5+placelauncherurl:https%3A%2F%2Fwww.roblox.com%2FGame%2FPlaceLauncher.ashx%3Frequest%3DRequestGameJob%26browserTrackerId%3D99%26placeId%3D1818%26gameId%3Daaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee%26isPlayTogetherGame%3Dfalse%26joinAttemptId%3D11111111-2222-4333-8444-555555555555%26joinAttemptOrigin%3DJoinInstance+browsertrackerid:99+robloxLocale:en_us+gameLocale:en_us+channel:+LaunchExp:InApp");
        assert!(!link.contains([' ', '"']));
    }
}
