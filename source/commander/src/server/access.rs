//! Who may ask: the gate every request passes before anything else is looked at.

/// What the gate knows about a request.
pub struct Asker<'a> {
    /// The name in the `Host` header, without port, in lower case.
    pub host_name: Option<&'a str>,
    /// The `Sec-Fetch-Site` header.
    pub sec_fetch_site: Option<&'a str>,
    /// Whether the request came from loopback; `None` on a Unix socket.
    pub peer_is_loopback: Option<bool>,
}

/// What the gate decides.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The request goes on to the routes.
    Allowed,
    /// The request is for a running page, settled by the run host's own rules.
    RunHost {
        /// The name before `.localhost` after a leading `run-`; empty when it has none.
        token: String,
    },
    /// The request is refused with 403; the text says why.
    Refused(&'static str),
}

/// The message of every refusal.
pub const REFUSAL: &str = "files are only shown to a browser that the Commander's host allows";

/// Decides whether a request may go on. A name ending in `.localhost` is the run host's, with
/// the token after `run-` or an empty one without it (unless
/// the request came from beyond loopback); any other request is refused when it came from beyond
/// loopback, when its host name is missing or not allowed, or when the browser says another site
/// made it.
pub fn judge(asker: &Asker, allowed_hosts: &[String]) -> Verdict {
    let from_beyond_loopback = asker.peer_is_loopback == Some(false);
    if let Some(host_name) = asker.host_name {
        if let Some(token) = host_name.strip_suffix(".localhost") {
            if from_beyond_loopback {
                return Verdict::Refused(REFUSAL);
            }
            // One address per folder: a name without `run-` is still a run host, never the
            // Commander, and its empty token is no folder's.
            let token = token.strip_prefix("run-").unwrap_or_default();
            return Verdict::RunHost {
                token: token.to_string(),
            };
        }
    }
    let host_allowed = asker
        .host_name
        .is_some_and(|name| allowed_hosts.iter().any(|allowed| allowed == name));
    let site_allowed = matches!(asker.sec_fetch_site, None | Some("same-origin" | "none"));
    if from_beyond_loopback || !host_allowed || !site_allowed {
        return Verdict::Refused(REFUSAL);
    }
    Verdict::Allowed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_may_ask() {
        let allowed: Vec<String> = ["localhost", "127.0.0.1", "[::1]"]
            .iter()
            .map(|name| name.to_string())
            .collect();
        let run = |token: &str| Verdict::RunHost {
            token: token.to_string(),
        };
        let refused = Verdict::Refused(REFUSAL);
        for (host, site, peer, expected) in [
            (Some("localhost"), None, None, Verdict::Allowed),
            (
                Some("127.0.0.1"),
                Some("same-origin"),
                Some(true),
                Verdict::Allowed,
            ),
            (Some("[::1]"), Some("none"), None, Verdict::Allowed),
            (Some("evil.example"), None, None, Verdict::Refused(REFUSAL)),
            (None, None, None, Verdict::Refused(REFUSAL)),
            (
                Some("localhost"),
                Some("cross-site"),
                None,
                Verdict::Refused(REFUSAL),
            ),
            (
                Some("localhost"),
                Some("same-site"),
                None,
                Verdict::Refused(REFUSAL),
            ),
            (
                Some("localhost"),
                None,
                Some(false),
                Verdict::Refused(REFUSAL),
            ),
            (
                Some("run-abc.localhost"),
                Some("cross-site"),
                None,
                run("abc"),
            ),
            (Some("x.localhost"), None, None, run("")),
            (Some("run-abc.localhost"), None, Some(false), refused),
            (
                Some("localhost.evil.example"),
                None,
                None,
                Verdict::Refused(REFUSAL),
            ),
            (Some("evil.localhost"), None, None, run("")),
            (Some("run-.localhost"), None, None, run("")),
        ] {
            let asker = Asker {
                host_name: host,
                sec_fetch_site: site,
                peer_is_loopback: peer,
            };
            assert_eq!(
                judge(&asker, &allowed),
                expected,
                "{host:?} {site:?} {peer:?}"
            );
        }
    }
}
