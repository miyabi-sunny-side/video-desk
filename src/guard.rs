//! What every request passes before a route: the desk has no login, so it answers only the
//! names it is opened by (this machine's name, an IP address, `localhost`, and the names the
//! settings add), against a name that points at it only for a while (DNS rebinding), and
//! changes nothing for a page of another site in the user's browser (`Origin`,
//! `Sec-Fetch-Site`). It is never shown in a frame of another page. `/healthz` answers whoever
//! asks.
use axum::{
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde_json::json;
use std::{
    collections::HashSet,
    net::IpAddr,
    sync::{Arc, Mutex},
};

/// The names other than IP addresses the desk is opened by: `localhost`, this machine's name
/// and its `.local`, and those the settings add (`hosts`), in lower case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names(HashSet<String>);

impl Names {
    /// The names of a machine called `machine` (when it is known), and `more`.
    #[must_use]
    pub fn new(machine: Option<&str>, more: &[String]) -> Self {
        let plain = |name: &str| name.trim().trim_end_matches('.').to_lowercase();
        let mut names = HashSet::from(["localhost".to_owned()]);
        if let Some(machine) = machine.map(plain).filter(|machine| !machine.is_empty()) {
            names.insert(format!("{machine}.local"));
            names.insert(machine);
        }
        names.extend(
            more.iter()
                .map(|name| plain(name))
                .filter(|name| !name.is_empty()),
        );
        Self(names)
    }

    /// The names of this machine ([`this_machine`]), and `more`.
    #[must_use]
    pub fn here(more: &[String]) -> Self {
        Self::new(this_machine().as_deref(), more)
    }

    /// Whether the desk answers a request to `name` (as [`host_of`] reads it).
    #[must_use]
    pub fn allows(&self, name: &str) -> bool {
        name.parse::<IpAddr>().is_ok() || self.0.contains(name)
    }
}

/// The name of this machine as the system tells it, if it does.
#[must_use]
pub fn this_machine() -> Option<String> {
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").ok();
    #[cfg(not(windows))]
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname")
        .or_else(|_| std::fs::read_to_string("/etc/hostname"))
        .ok();
    name.map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

/// Whether `host` is a valid configured hostname (letters, digits, `.`, `-`, `_`, no scheme or port).
#[must_use]
pub fn is_valid_host_name(host: &str) -> bool {
    let trimmed = host.trim().trim_end_matches('.');
    !trimmed.is_empty()
        && trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
}

/// The name and the port of a `Host` header (`agent-hub:5018`, `[::1]:5018`), the name in
/// lower case without a dot at its end; none when it is no name of a host.
#[must_use]
pub fn host_of(header: &str) -> Option<(String, Option<u16>)> {
    let port = |text: &str| text.parse::<u16>().ok();
    let (name, port) = if let Some(rest) = header.strip_prefix('[') {
        // an IPv6 address
        let (address, after) = rest.split_once(']')?;
        address.parse::<std::net::Ipv6Addr>().ok()?;
        let port = match after {
            "" => None,
            _ => Some(port(after.strip_prefix(':')?)?),
        };
        (address.to_lowercase(), port)
    } else {
        let (name, port) = match header.split_once(':') {
            Some((name, after)) => (name, Some(port(after)?)),
            None => (header, None),
        };
        let name = name.trim_end_matches('.');
        let named = !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'));
        if !named {
            return None;
        }
        (name.to_lowercase(), port)
    };
    Some((name, port))
}

/// The name and the port of an `Origin` (`http://agent-hub:5018`), the port the scheme's own
/// when none is told; none for an opaque origin (`null`) or one of no form.
fn origin_of(origin: &str) -> Option<(String, u16)> {
    let (scheme, rest) = origin.split_once("://")?;
    let default = match scheme.to_ascii_lowercase().as_str() {
        "http" => 80,
        "https" => 443,
        _ => return None,
    };
    let (name, port) = host_of(rest)?;
    Some((name, port.unwrap_or(default)))
}

/// Whether a request with `method`, sent to `host` (its `Host` header), comes from a page of
/// another site: one that changes something (neither GET nor HEAD nor OPTIONS) whose `origin`
/// is another than the desk it is sent to, or that the browser tells is cross-site
/// (`fetch_site`). A request with neither (a program, another server) is not.
#[must_use]
pub fn cross_site(
    method: &Method,
    host: &str,
    origin: Option<&str>,
    fetch_site: Option<&str>,
) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return false;
    }
    if fetch_site.is_some_and(|site| site.eq_ignore_ascii_case("cross-site")) {
        return true;
    }
    let Some(origin) = origin else {
        return false;
    };
    let Some((name, port)) = host_of(host) else {
        return true;
    };
    // a host told without its port is at the port of the scheme it was opened by (a proxy of
    // https in front of the desk tells the name alone)
    origin_of(origin).is_none_or(|(from, at)| {
        from != name || port.map_or(!matches!(at, 80 | 443), |port| port != at)
    })
}

/// What the guard keeps: the names it answers, and the names and origins it has told of
/// refusing, so that one asked again and again is logged once.
#[derive(Debug)]
pub struct Guard {
    names: Names,
    told: Mutex<HashSet<String>>,
}

/// How many refusals are logged, each name or origin once.
const TOLD: usize = 64;

impl Guard {
    #[must_use]
    pub fn new(names: Names) -> Arc<Self> {
        Arc::new(Self {
            names,
            told: Mutex::new(HashSet::new()),
        })
    }

    /// Logs that `what` was refused, once.
    fn tell(&self, what: &str, why: &str) {
        let mut told = self
            .told
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if told.len() < TOLD && told.insert(what.to_owned()) {
            tracing::warn!(%what, "a request was refused: {why}");
        }
    }
}

/// The answer that refuses a request to `path`, with `why`: JSON for the API, text otherwise.
fn refused(path: &str, status: StatusCode, code: &str, why: &str) -> Response {
    if path.starts_with("/api") {
        (status, axum::Json(json!({ "error": code, "message": why }))).into_response()
    } else {
        (status, format!("{why}\n")).into_response()
    }
}

/// Lets a request through to the routes when it comes from where it may, and keeps every
/// answer out of the frames of other pages.
pub async fn guard(State(guard): State<Arc<Guard>>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let mut response = if path == "/healthz" {
        next.run(request).await
    } else {
        match check(&guard, &request) {
            Ok(()) => next.run(request).await,
            Err((status, code, why)) => refused(&path, status, code, &why),
        }
    };
    let headers = response.headers_mut();
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("frame-ancestors 'none'"),
    );
    response
}

/// Why `request` is refused, if it is.
fn check(guard: &Guard, request: &Request) -> Result<(), (StatusCode, &'static str, String)> {
    let headers = request.headers();
    let text = |name: header::HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    let Some(host) = text(header::HOST) else {
        return Err((
            StatusCode::BAD_REQUEST,
            "bad_request",
            "the request names no host (Host)".to_owned(),
        ));
    };
    let Some((name, _)) = host_of(host) else {
        return Err((
            StatusCode::BAD_REQUEST,
            "bad_request",
            format!("{host:?} is no name of a host"),
        ));
    };
    if !guard.names.allows(&name) {
        guard.tell(&name, "the desk is not opened by this name");
        return Err((
            StatusCode::FORBIDDEN,
            "forbidden",
            format!(
                "{name} は video-desk を開く名前にありません。この PC の名前・IP アドレス・localhost で開くか、設定（desk.yaml）の hosts に {name} を足してください。"
            ),
        ));
    }
    let origin = text(header::ORIGIN);
    let fetch_site = text(header::HeaderName::from_static("sec-fetch-site"));
    if cross_site(request.method(), host, origin, fetch_site) {
        let from = origin.unwrap_or("another site");
        guard.tell(from, "it came from a page of another site");
        return Err((
            StatusCode::FORBIDDEN,
            "forbidden",
            format!(
                "{from} のページからの要求は受けません（video-desk の画面から操作してください）。"
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        Names::new(
            Some("Agent-Hub"),
            &["desk.example.ts.net".to_owned(), " Other.Name. ".to_owned()],
        )
    }

    #[test]
    fn the_desk_answers_an_address_localhost_this_machine_and_the_names_added() {
        let names = names();
        for name in [
            "127.0.0.1",
            "192.168.1.20",
            "::1",
            "fe80::1",
            "localhost",
            "agent-hub",
            "agent-hub.local",
            "desk.example.ts.net",
            "other.name",
        ] {
            assert!(names.allows(name), "allowed host: {name}");
        }
        for name in [
            "evil.example",
            "rebind.attacker.example",
            "agent-hub.evil.example",
            "localhost.evil.example",
            "127.0.0.1.nip.io",
            "",
        ] {
            assert!(!names.allows(name), "refused host: {name}");
        }
        assert!(
            Names::new(None, &[]).allows("localhost"),
            "localhost always allowed"
        );
        assert!(
            !Names::new(None, &[]).allows("agent-hub"),
            "unknown machine name refused when unset"
        );
    }

    #[test]
    fn a_host_is_read_as_its_name_and_port() {
        assert_eq!(
            host_of("127.0.0.1:5018"),
            Some(("127.0.0.1".into(), Some(5018))),
            "ipv4 with port"
        );
        assert_eq!(
            host_of("Agent-Hub:5018"),
            Some(("agent-hub".into(), Some(5018))),
            "hostname lowercased"
        );
        assert_eq!(
            host_of("agent-hub."),
            Some(("agent-hub".into(), None)),
            "trailing dot trimmed"
        );
        assert_eq!(
            host_of("[::1]:5018"),
            Some(("::1".into(), Some(5018))),
            "ipv6 with port"
        );
        assert_eq!(
            host_of("[fe80::1]"),
            Some(("fe80::1".into(), None)),
            "ipv6 without port"
        );
        for broken in [
            "",
            ":5018",
            "a b:5018",
            "user@host",
            "host/path",
            "host:port",
            "host:99999",
            "[::1",
            "::1",
        ] {
            assert_eq!(host_of(broken), None, "broken host: {broken:?}");
        }
    }

    #[test]
    fn a_change_from_a_page_of_another_site_is_refused() {
        let post = Method::POST;
        let host = "agent-hub:5018";
        assert!(
            cross_site(&post, host, Some("http://evil.example"), None),
            "different host origin"
        );
        assert!(
            cross_site(&post, host, Some("http://agent-hub:5019"), None),
            "another port"
        );
        assert!(
            cross_site(&post, "agent-hub", Some("https://agent-hub:8443"), None),
            "a port of no scheme's own"
        );
        assert!(
            cross_site(&post, host, Some("null"), None),
            "an opaque origin"
        );
        assert!(
            cross_site(&Method::DELETE, host, None, Some("cross-site")),
            "sec-fetch-site cross-site"
        );
        assert!(
            cross_site(
                &Method::PUT,
                "127.0.0.1",
                Some("http://127.0.0.1:80/"),
                None
            ),
            "no origin has a path"
        );
    }

    #[test]
    fn a_change_of_the_desk_itself_or_of_a_program_goes_through() {
        let post = Method::POST;
        assert!(
            !cross_site(
                &post,
                "agent-hub:5018",
                Some("http://agent-hub:5018"),
                Some("same-origin")
            ),
            "same origin browser request"
        );
        assert!(
            !cross_site(&post, "Agent-Hub:5018", Some("http://agent-hub:5018"), None),
            "case-insensitive host match"
        );
        assert!(
            !cross_site(&post, "127.0.0.1", Some("http://127.0.0.1:80"), None),
            "default http port"
        );
        assert!(
            !cross_site(&post, "127.0.0.1", Some("http://127.0.0.1"), None),
            "implicit http port"
        );
        // a proxy of https in front of the desk, which tells the name alone
        assert!(
            !cross_site(
                &post,
                "desk.example.ts.net",
                Some("https://desk.example.ts.net"),
                None
            ),
            "https proxy without port in Host"
        );
        assert!(
            !cross_site(&post, "[::1]:5018", Some("http://[::1]:5018"), None),
            "ipv6 same origin"
        );
        assert!(
            !cross_site(&post, "agent-hub:5018", None, None),
            "curl, another server, MCP"
        );
        assert!(
            !cross_site(&post, "agent-hub:5018", None, Some("none")),
            "typed into the address bar"
        );
        // what changes nothing is answered to whoever asks, as the browser keeps it from them
        for method in [Method::GET, Method::HEAD, Method::OPTIONS] {
            assert!(
                !cross_site(
                    &method,
                    "agent-hub:5018",
                    Some("http://evil.example"),
                    Some("cross-site")
                ),
                "safe method {method} allowed"
            );
        }
    }
}
