//! Hiding secret values in how an MCP Server runs. Environment variables and
//! headers are only ever listed by name (their values never leave the
//! adapters); this masks the two places a key can hide in plain sight: a
//! command's arguments and a server's address.

/// Shown in place of a hidden value.
pub(crate) const HIDDEN: &str = "•••";

/// Words that mark an argument or parameter as a secret.
const SECRET_WORDS: [&str; 9] = [
    "key",
    "token",
    "secret",
    "password",
    "passwd",
    "auth",
    "bearer",
    "credential",
    "pat",
];

/// Prefixes of well-known kinds of key, masked wherever they appear.
const KEY_PREFIXES: [&str; 8] = [
    "sk-",
    "ghp_",
    "gho_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
    "glpat-",
    "AKIA",
];

fn secret_name(name: &str) -> bool {
    let name = name.trim_start_matches('-').to_ascii_lowercase();
    SECRET_WORDS.iter().any(|word| {
        name.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|part| part == *word || (part.len() > word.len() && part.ends_with(word)))
    })
}

fn looks_like_a_key(value: &str) -> bool {
    KEY_PREFIXES.iter().any(|prefix| value.starts_with(prefix))
}

/// Whether a well-known kind of key is anywhere in `text`.
pub(crate) fn holds_a_key(text: &str) -> bool {
    KEY_PREFIXES.iter().any(|prefix| {
        text.match_indices(prefix)
            .any(|(at, _)| !text[..at].ends_with(|c: char| c.is_ascii_alphanumeric()))
    })
}

/// `args` with the value of every secret-looking flag hidden: the argument
/// after `--api-key`, the part after `=` in `--token=…` or `API_KEY=…`, and
/// anything that starts like a well-known key.
pub(crate) fn args(args: &[String]) -> Vec<String> {
    let mut shown = Vec::with_capacity(args.len());
    let mut hide_next = false;
    for arg in args {
        if hide_next && !arg.starts_with('-') {
            shown.push(HIDDEN.to_owned());
            hide_next = false;
            continue;
        }
        hide_next = false;
        if let Some((name, value)) = arg.split_once('=') {
            if secret_name(name) || looks_like_a_key(value) {
                shown.push(format!("{name}={HIDDEN}"));
                continue;
            }
        } else if arg.starts_with('-') && secret_name(arg) {
            hide_next = true;
        }
        if looks_like_a_key(arg) {
            shown.push(HIDDEN.to_owned());
        } else {
            shown.push(arg.clone());
        }
    }
    shown
}

/// `url` with every query value and any password hidden; the scheme, host,
/// path and parameter names stay.
pub(crate) fn url(url: &str) -> String {
    let (before_query, query) = match url.split_once('?') {
        Some((before, query)) => (before, Some(query)),
        None => (url, None),
    };
    let mut shown = match before_query.split_once("://") {
        Some((scheme, rest)) => {
            let (authority, path) = match rest.find('/') {
                Some(at) => rest.split_at(at),
                None => (rest, ""),
            };
            let authority = match authority.rsplit_once('@') {
                Some((_, host)) => format!("{HIDDEN}@{host}"),
                None => authority.to_owned(),
            };
            format!("{scheme}://{authority}{path}")
        }
        None => before_query.to_owned(),
    };
    if let Some(query) = query {
        let (query, fragment) = match query.split_once('#') {
            Some((query, fragment)) => (query, Some(fragment)),
            None => (query, None),
        };
        let parts: Vec<String> = query
            .split('&')
            .map(|part| match part.split_once('=') {
                Some((name, _)) => format!("{name}={HIDDEN}"),
                None => part.to_owned(),
            })
            .collect();
        shown.push('?');
        shown.push_str(&parts.join("&"));
        if fragment.is_some() {
            shown.push_str("#…");
        }
    }
    shown
}

/// A Source's `address` as iskillo shows it: a URL without its user and
/// password, every query value hidden, scheme, host and path kept (so it
/// still leads to the repository); anything else (`owner/repo`,
/// `git@host:path`, which has no password) as it is.
pub(crate) fn without_credentials(address: &str) -> String {
    match address.split_once("://") {
        Some((scheme, rest)) => {
            let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            let (authority, tail) = rest.split_at(end);
            let host = authority
                .rsplit_once('@')
                .map_or(authority, |(_, host)| host);
            url(&format!("{scheme}://{host}{tail}"))
        }
        None => address.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_address_loses_its_user_password_and_query_values() {
        assert_eq!(
            without_credentials("https://bot:tok3n@gitlab.invalid/a/b.git?private_token=x#main"),
            format!("https://gitlab.invalid/a/b.git?private_token={HIDDEN}#…")
        );
        assert_eq!(
            without_credentials("https://tok3n@host.invalid"),
            "https://host.invalid"
        );
        assert_eq!(
            without_credentials("https://github.com/acme/skills.git"),
            "https://github.com/acme/skills.git"
        );
        for kept in ["acme/skills", "git@github.com:acme/skills.git"] {
            assert_eq!(without_credentials(kept), kept);
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn ordinary_arguments_stay() {
        let plain = strings(&["-y", "weather-mcp@1.4.2", "--port", "8080", "--keyboard"]);
        assert_eq!(args(&plain), plain);
    }

    #[test]
    fn secret_flags_and_known_key_shapes_are_hidden() {
        assert_eq!(
            args(&strings(&[
                "--api-key",
                "abc",
                "--github-pat=x",
                "API_TOKEN=y",
                "sk-live-123",
                "--auth",
                "--next"
            ])),
            strings(&[
                "--api-key",
                HIDDEN,
                "--github-pat=•••",
                "API_TOKEN=•••",
                HIDDEN,
                "--auth",
                "--next"
            ])
        );
    }

    #[test]
    fn addresses_keep_their_host_and_path_but_not_query_values_or_passwords() {
        assert_eq!(url("https://a.example/mcp"), "https://a.example/mcp");
        assert_eq!(
            url("https://user:pw@a.example/mcp?key=1&x"),
            "https://•••@a.example/mcp?key=•••&x"
        );
    }
}
