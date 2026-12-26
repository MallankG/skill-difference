//! Hides passwords and keys before a server's settings leave this module, and
//! puts the stored ones back when the page sends the hidden form.

use serde_json::Value;

use crate::error::{Error, Result};

/// Shown instead of a secret.
pub const MASK: &str = "••••";

/// Words that show a setting holds a secret, such as `--api-key`.
const SECRET_WORDS: [&str; 9] =
    ["key", "token", "secret", "password", "passwd", "auth", "credential", "bearer", "cookie"];

/// How well-known services start their keys.
const TOKEN_STARTS: [&str; 9] =
    ["sk-", "ghp_", "gho_", "ghs_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "eyJ"];

/// Hides every argument that looks secret. It is better to hide too much: the
/// stored value is kept either way.
pub fn mask_args(args: &[String]) -> Vec<String> {
    let mut previous = None;
    let mut masked = Vec::new();
    for arg in args {
        masked.push(mask_text(arg, previous));
        previous = Some(arg.as_str());
    }
    masked
}

/// Hides the secrets in one text. `previous` is the argument before it, because
/// in `--token abc` only the first part says that the second one is secret.
pub fn mask_text(text: &str, previous: Option<&str>) -> String {
    if let Some(masked) = previous.and_then(|flag| mask_after_flag(text, flag)) {
        return masked;
    }
    for flag in ["--header", "--env"] {
        let value = text.strip_prefix(flag).and_then(|rest| rest.strip_prefix('='));
        if let Some(masked) = value.and_then(|value| mask_after_flag(value, flag)) {
            return format!("{flag}={masked}");
        }
    }
    // One argument can hold a whole command, as in `sh -c "tool --token abc"`.
    let mut masked = String::new();
    let mut previous = None;
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        let hidden = previous
            .and_then(|flag| mask_after_flag(word, flag))
            .unwrap_or_else(|| mask_word(word));
        masked.push_str(&hidden);
        masked.push_str(&piece[word.len()..]);
        previous = Some(word);
    }
    masked
}

/// `None` when `flag` does not make the next text secret.
fn mask_after_flag(text: &str, flag: &str) -> Option<String> {
    match flag {
        // `docker run -e NAME=value`. Without a value it is only a name.
        "-e" | "--env" => {
            return text.split_once('=').map(|(name, _)| format!("{name}={MASK}"));
        }
        "-H" | "--header" => {
            let name = text.split_once(':').map(|(name, _)| format!("{name}: "));
            return Some(format!("{}{MASK}", name.unwrap_or_default()));
        }
        _ => {}
    }
    let scheme = flag.eq_ignore_ascii_case("bearer") || flag.eq_ignore_ascii_case("basic");
    let secret_flag = flag.starts_with('-') && !flag.contains('=') && is_secret_name(flag);
    let is_value = !text.is_empty() && !text.starts_with("--");
    ((scheme || secret_flag) && is_value).then(|| MASK.to_string())
}

fn mask_word(word: &str) -> String {
    if TOKEN_STARTS.iter().any(|start| word.starts_with(start)) && word.len() >= 20 {
        return MASK.to_string();
    }
    match word.split_once('=') {
        Some((name, value)) if !name.contains("://") => {
            if is_secret_name(name) && !value.is_empty() {
                format!("{name}={MASK}")
            } else {
                format!("{name}={}", mask_url(value))
            }
        }
        _ => mask_url(word),
    }
}

/// Hides `user:password@` and secret parts after `?` in an address.
pub fn mask_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_string() };
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(host_end);
    let host = match host.rsplit_once('@') {
        Some((login, host)) => match login.split_once(':') {
            Some((user, _)) => format!("{user}:{MASK}@{host}"),
            // A lone name in a web address is often a token.
            None if scheme.contains("http") => format!("{MASK}@{host}"),
            None => format!("{login}@{host}"),
        },
        None => host.to_string(),
    };
    let path = match path.split_once('?') {
        Some((path, query)) => {
            let parts: Vec<String> = query.split('&').map(mask_query_part).collect();
            format!("{path}?{}", parts.join("&"))
        }
        None => path.to_string(),
    };
    format!("{scheme}://{host}{path}")
}

fn mask_query_part(part: &str) -> String {
    match part.split_once('=') {
        Some((name, _)) if is_secret_name(name) => format!("{name}={MASK}"),
        _ => part.to_string(),
    }
}

fn is_secret_name(name: &str) -> bool {
    let name = name.to_lowercase();
    SECRET_WORDS.iter().any(|word| name.contains(word))
}

/// Turns `••••` back into the stored value. `what` names the setting in the
/// error, never its value.
pub fn unmask_value(new: &str, stored: Option<&Value>, what: &str) -> Result<Value> {
    match stored {
        Some(stored) if new == MASK => Ok(stored.clone()),
        _ if new.contains(MASK) => Err(nothing_to_keep(what)),
        _ => Ok(Value::from(new)),
    }
}

/// The same for a text that is only partly hidden, such as an address.
pub fn unmask_text(new: &str, stored: Option<&str>, what: &str) -> Result<String> {
    match stored {
        _ if !new.contains(MASK) => Ok(new.to_string()),
        Some(stored) if mask_text(stored, None) == new => Ok(stored.to_string()),
        _ => Err(nothing_to_keep(what)),
    }
}

/// The same for arguments, which the person may also have moved or removed.
pub fn unmask_args(new: &[String], stored: &[String]) -> Result<Vec<String>> {
    let masked = mask_args(stored);
    // An argument is recognized by its hidden form and the one before it, so
    // `--token ••••` can never receive the value of `--password ••••`.
    let same = |old: usize, index: usize| {
        masked[old] == new[index]
            && old.checked_sub(1).map(|before| &masked[before])
                == index.checked_sub(1).map(|before| &new[before])
    };
    let mut args = Vec::new();
    for (index, arg) in new.iter().enumerate() {
        if !arg.contains(MASK) {
            args.push(arg.clone());
            continue;
        }
        let matches: Vec<usize> = (0..stored.len()).filter(|&old| same(old, index)).collect();
        let old = match matches[..] {
            [only] => only,
            // Several look the same. Trust the position only if nothing moved.
            _ if masked == new => index,
            _ => return Err(nothing_to_keep("a hidden argument")),
        };
        args.push(stored[old].clone());
    }
    Ok(args)
}

fn nothing_to_keep(what: &str) -> Error {
    Error::invalid(format!(
        "Please type the value of {what} again. There is no saved value to keep for it."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(args: &[&str]) -> Vec<String> {
        args.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn hides_secrets_in_arguments() {
        let cases: [(&[&str], &[&str]); 9] = [
            (&["--api-key", "abc"], &["--api-key", MASK]),
            (&["--token=abc", "-y"], &["--token=••••", "-y"]),
            (&["-e", "HOME=/x", "-e", "ONLY_NAME"], &["-e", "HOME=••••", "-e", "ONLY_NAME"]),
            (&["--header", "Authorization: Bearer a b"], &["--header", "Authorization: ••••"]),
            (&["--header=X-Key:abc"], &["--header=X-Key: ••••"]),
            (&["postgres://me:pw@db/x"], &["postgres://me:••••@db/x"]),
            (&["https://a.b/?api_key=1&x=2"], &["https://a.b/?api_key=••••&x=2"]),
            (&["-c", "run --token abc  now"], &["-c", "run --token ••••  now"]),
            (&["ghp_0123456789abcdefghij"], &[MASK]),
        ];
        for (args, expected) in cases {
            assert_eq!(mask_args(&list(args)), expected);
        }
        let plain = list(&["-y", "@scope/server", "/some/path", "--port=80", "https://a.b/c"]);
        assert_eq!(mask_args(&plain), plain);
    }

    #[test]
    fn puts_stored_arguments_back() {
        let stored = list(&["-y", "--token", "one", "--password", "two"]);
        assert_eq!(unmask_args(&mask_args(&stored), &stored).unwrap(), stored);

        let moved = list(&["--password", MASK, "--token", MASK]);
        let expected = list(&["--password", "two", "--token", "one"]);
        assert_eq!(unmask_args(&moved, &stored).unwrap(), expected);
        assert!(unmask_args(&list(&["--other-key", MASK]), &stored).is_err());
    }

    #[test]
    fn never_guesses_between_arguments_that_look_the_same() {
        let stored = list(&["-e", "KEY=one", "-e", "KEY=two"]);
        assert_eq!(unmask_args(&mask_args(&stored), &stored).unwrap(), stored);
        assert!(unmask_args(&list(&["-e", "KEY=••••"]), &stored).is_err());
    }

    #[test]
    fn a_changed_address_needs_its_password_again() {
        let stored = Some("https://me:pw@a.b/mcp");
        let same = unmask_text("https://me:••••@a.b/mcp", stored, "the address").unwrap();
        assert_eq!(same, "https://me:pw@a.b/mcp");
        assert!(unmask_text("https://me:••••@evil.example/mcp", stored, "the address").is_err());
    }
}
