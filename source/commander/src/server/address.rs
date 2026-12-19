//! The parts of a request's address that need no HTTP library: percent-coding, the path's
//! names, the query, and the `Host` header taken apart.

/// The part of a request target before its query.
pub fn path_of(target: &str) -> &str {
    target.split_once('?').map_or(target, |(path, _)| path)
}

/// A path's names after the first '/', each percent-decoded; `None` when one is not UTF-8.
pub fn names_of(path: &str) -> Option<Vec<String>> {
    let path = path.strip_prefix('/').unwrap_or(path);
    path.split('/')
        .map(|name| String::from_utf8(percent_decode(name)).ok())
        .collect()
}

/// The query's pairs, each part decoded (`None` when not UTF-8); a pair without '=' has an
/// empty value.
pub fn query_pairs(target: &str) -> impl Iterator<Item = (Option<String>, Option<String>)> + '_ {
    let query = target.split_once('?').map_or("", |(_, query)| query);
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode_query_part(key), decode_query_part(value))
        })
}

/// The first value of `name` in the request target's query.
pub fn query_value_of(target: &str, name: &str) -> Option<String> {
    query_pairs(target)
        .find(|(key, _)| key.as_deref() == Some(name))
        .and_then(|(_, value)| value)
}

/// One part of a query, with '+' as a space and percent-decoded; `None` when not UTF-8.
fn decode_query_part(part: &str) -> Option<String> {
    String::from_utf8(percent_decode(&part.replace('+', " "))).ok()
}

/// The bytes of `text` with each `%XX` turned into its byte; a '%' without two hex digits stays.
fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = bytes.get(index + 1).and_then(|&byte| hex_value(byte));
            let low = bytes.get(index + 2).and_then(|&byte| hex_value(byte));
            if let (Some(high), Some(low)) = (high, low) {
                decoded.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    decoded
}

/// `text` with every byte but ASCII letters, digits and `-._~` written as `%XX`, so it stands
/// in an address as one name.
pub fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Whether `name` is exactly what a `Host` header without a port is taken apart into: a name
/// in lower case of `a-z 0-9 . -` without a dot at the end, or an IPv6 literal in brackets.
pub fn is_host_name(name: &str) -> bool {
    parse_host_header(name).is_some_and(|host| host.port.is_none() && host.name == name)
}

/// The value of one hex digit.
fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

/// A well-formed `Host` header, taken apart.
#[derive(Debug, PartialEq, Eq)]
pub struct HostHeader {
    /// The name in lower case, without a dot at the end; an IPv6 literal keeps its brackets.
    pub name: String,
    /// The port, when one was sent.
    pub port: Option<u16>,
}

/// Takes a `Host` header value apart. It is well formed only when all of it (trimmed, lower-cased)
/// is `NAME` or `NAME:PORT`: NAME is `a-z 0-9 . -` (one dot at the end is dropped) or an IPv6
/// literal in brackets, PORT is 1 to 5 digits. Anything else is `None`.
pub fn parse_host_header(value: &str) -> Option<HostHeader> {
    let value = value.trim().to_ascii_lowercase();
    let (name, port) = if value.starts_with('[') {
        let end = value.find(']')?;
        let inside = &value[1..end];
        if inside.is_empty()
            || !inside
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b':' || byte == b'.')
        {
            return None;
        }
        let after = &value[end + 1..];
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?),
        };
        (value[..=end].to_string(), port)
    } else {
        let (name, port) = match value.split_once(':') {
            Some((name, port)) => (name, Some(port)),
            None => (value.as_str(), None),
        };
        let name = name.strip_suffix('.').unwrap_or(name);
        if name.is_empty()
            || !name.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b".-".contains(&byte)
            })
        {
            return None;
        }
        (name.to_string(), port)
    };
    let port = match port {
        None => None,
        Some(digits) => {
            if digits.is_empty()
                || digits.len() > 5
                || !digits.bytes().all(|byte| byte.is_ascii_digit())
            {
                return None;
            }
            Some(digits.parse::<u16>().ok()?)
        }
    };
    Some(HostHeader { name, port })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_names_are_decoded_one_by_one() {
        assert_eq!(
            names_of("/files/a%20b/c%2Fd"),
            Some(vec![
                "files".to_string(),
                "a b".to_string(),
                "c/d".to_string()
            ])
        );
        assert_eq!(names_of("/"), Some(vec![String::new()]));
    }

    #[test]
    fn a_path_that_is_not_utf8_has_no_names() {
        assert_eq!(names_of("/files/%FF"), None);
    }

    #[test]
    fn query_values_are_decoded() {
        assert_eq!(
            query_value_of("/api/list?path=%2Fa+b%2B%25", "path"),
            Some("/a b+%".to_string())
        );
        assert_eq!(query_value_of("/api/list?path=%FF", "path"), None);
        assert_eq!(query_value_of("/api/list", "path"), None);
        assert_eq!(query_value_of("/?page&path=x", "page"), Some(String::new()));
    }

    #[test]
    fn the_path_is_without_its_query() {
        assert_eq!(path_of("/api/list?path=%2F"), "/api/list");
        assert_eq!(path_of("/a%20b"), "/a%20b");
    }

    #[test]
    fn a_name_is_percent_encoded_whole() {
        assert_eq!(percent_encode("my page.html"), "my%20page.html");
        assert_eq!(percent_encode("a/b?c#d%é"), "a%2Fb%3Fc%23d%25%C3%A9");
        assert_eq!(percent_encode("A-z_0.9~"), "A-z_0.9~");
        let odd = "a b/c%d#é";
        assert_eq!(percent_decode(&percent_encode(odd)), odd.as_bytes());
    }

    #[test]
    fn host_names_are_what_the_parser_gives() {
        for name in ["localhost", "files.example", "127.0.0.1", "[::1]", "a-1.b"] {
            assert!(is_host_name(name), "{name}");
        }
        for name in [
            "Files.example",
            "files.example.",
            "a:80",
            "[::1]:80",
            "a b",
            "",
        ] {
            assert!(!is_host_name(name), "{name}");
        }
    }

    #[test]
    fn a_lone_percent_stays() {
        assert_eq!(percent_decode("100%"), b"100%");
        assert_eq!(percent_decode("%zz%4"), b"%zz%4");
    }

    /// The name and port of a well-formed `Host` value.
    fn host_of(value: &str) -> Option<(String, Option<u16>)> {
        parse_host_header(value).map(|host| (host.name, host.port))
    }

    #[test]
    fn host_names_lose_port_case_and_dot() {
        assert_eq!(host_of("localhost"), Some(("localhost".into(), None)));
        assert_eq!(
            host_of("LOCALHOST:8080"),
            Some(("localhost".into(), Some(8080)))
        );
        assert_eq!(host_of("localhost."), Some(("localhost".into(), None)));
        assert_eq!(host_of("[::1]:7878"), Some(("[::1]".into(), Some(7878))));
        assert_eq!(
            host_of("127.0.0.1:80"),
            Some(("127.0.0.1".into(), Some(80)))
        );
        assert_eq!(host_of("a.localhost."), Some(("a.localhost".into(), None)));
    }

    #[test]
    fn host_values_that_are_more_than_a_name_and_port_are_refused() {
        for value in [
            "localhost:80; script-src 'unsafe-inline'",
            "localhost:80 evil.example",
            "localhost:",
            "localhost:abc",
            "localhost:123456",
            "local host",
            "[::1",
            "a/b",
            "user@localhost",
            "",
        ] {
            assert_eq!(host_of(value), None, "{value:?}");
        }
    }
}
