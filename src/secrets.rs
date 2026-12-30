//! Looks for passwords and keys that somebody left inside a skill.
//!
//! Skills are shared and backed up, so a key inside one travels with it. Like
//! the safety check, this only knows common patterns: finding nothing does not
//! prove that nothing is there. The secret itself is never shown or stored.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::files;
use crate::safety::{Finding, Level};

/// Larger files are not read.
const MAX_BYTES: u64 = 1024 * 1024;
const MAX_FILES: usize = 2_000;
const MAX_FINDINGS: usize = 20;

struct Rule {
    title: &'static str,
    pattern: Regex,
    level: Level,
}

/// In each pattern, the group `s` is the secret.
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let rule = |title, pattern: &str, level| Rule {
        title,
        pattern: Regex::new(pattern).expect("the patterns are tested"),
        level,
    };
    vec![
        rule(
            "Private key",
            r"-----BEGIN [A-Z ]*PRIVATE KEY(?: BLOCK)?-----\s+(?:[A-Za-z-]+:.*\s+)*(?P<s>[A-Za-z0-9+/=]{40,})",
            Level::Danger,
        ),
        rule("AWS key", r"\b(?P<s>(?:AKIA|ASIA)[A-Z0-9]{16})\b", Level::Danger),
        rule(
            "GitHub key",
            r"\b(?P<s>gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{60,})",
            Level::Danger,
        ),
        rule("GitLab key", r"\b(?P<s>glpat-[A-Za-z0-9_-]{20,})", Level::Danger),
        rule("Anthropic key", r"\b(?P<s>sk-ant-[A-Za-z0-9_-]{32,})", Level::Danger),
        rule(
            "OpenAI key",
            r"\b(?P<s>sk-(?:proj-|svcacct-)[A-Za-z0-9_-]{32,}|sk-[A-Za-z0-9]{40,})",
            Level::Danger,
        ),
        rule("Google key", r"\b(?P<s>AIza[A-Za-z0-9_-]{35})", Level::Danger),
        rule(
            "Slack key",
            r"(?P<s>\bxox[abeprs]-[A-Za-z0-9-]{20,}|hooks\.slack\.com/services/T\w+/B\w+/\w{20,})",
            Level::Danger,
        ),
        rule("Stripe key", r"\b(?P<s>[rs]k_live_[A-Za-z0-9]{20,})", Level::Danger),
        rule("npm key", r"\b(?P<s>npm_[A-Za-z0-9]{36})\b", Level::Danger),
        rule("Hugging Face key", r"\b(?P<s>hf_[A-Za-z0-9]{32,})\b", Level::Danger),
        rule("SendGrid key", r"\b(?P<s>SG\.[\w-]{22}\.[\w-]{43})", Level::Danger),
        rule("Telegram key", r"\b(?P<s>[0-9]{8,10}:AA[A-Za-z0-9_-]{33})\b", Level::Danger),
        rule(
            "Password inside an address",
            r#"\b[a-z][a-z0-9+.-]*://[^\s/:@"'<>]*:(?P<s>[^\s/:@"'<>]{8,})@[\w-]"#,
            Level::Warning,
        ),
        rule(
            "Looks like a password or key",
            r#"(?i)(?:password|passwd|secret|api[_-]?key|access[_-]?key|token)["']?\s*[:=]\s*["']?(?P<s>[A-Za-z0-9+/_-]{20,}={0,2})(?:["'\s,;]|$)"#,
            Level::Warning,
        ),
    ]
});

/// Checks every text file of a skill.
pub fn check(folder: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut waiting = vec![(folder.to_path_buf(), String::new())];
    let mut read = 0;
    while let Some((folder, prefix)) = waiting.pop() {
        for path in files::entries(&folder).unwrap_or_default() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            // Links are not copied to other places, and `.git` is never shared.
            if files::is_link(&path) || name == ".git" {
                continue;
            }
            let name = format!("{prefix}{name}");
            if path.is_dir() {
                waiting.push((path, format!("{name}/")));
                continue;
            }
            read += 1;
            if read > MAX_FILES || findings.len() >= MAX_FINDINGS {
                return sorted(findings);
            }
            let is_small = fs::metadata(&path).is_ok_and(|data| data.len() <= MAX_BYTES);
            if is_small && let Ok(bytes) = fs::read(&path) {
                check_text(&name, &String::from_utf8_lossy(&bytes), &mut findings);
            }
        }
    }
    sorted(findings)
}

/// Where a secret is, for one line of text.
pub fn place(finding: &Finding) -> String {
    let line = finding.line.map_or(String::new(), |line| format!(":{line}"));
    format!("{}{line}, {}", finding.file, finding.title)
}

fn sorted(mut findings: Vec<Finding>) -> Vec<Finding> {
    findings.sort_by(|a, b| (b.level, &a.file, a.line).cmp(&(a.level, &b.file, b.line)));
    findings.truncate(MAX_FINDINGS);
    findings
}

fn check_text(file: &str, text: &str, findings: &mut Vec<Finding>) {
    if text.contains('\0') {
        return;
    }
    let mut lines = HashSet::new();
    for rule in RULES.iter() {
        // These rules only guess. Packed libraries and tests are full of values
        // that look like a password. The shape of a real key counts anywhere.
        if rule.level != Level::Danger && is_library_or_test(file) {
            continue;
        }
        for found in rule.pattern.captures_iter(text) {
            let secret = &found["s"];
            let line = text[..found.get(0).map_or(0, |all| all.start())].matches('\n').count() + 1;
            let is_real = match rule.level {
                Level::Danger => !is_example(secret),
                _ => !is_example(secret) && is_random(secret, rule.title),
            };
            // One line is one secret, whatever number of rules it matches.
            if is_real && lines.insert(line) {
                findings.push(Finding {
                    level: rule.level,
                    title: rule.title.to_string(),
                    file: file.to_string(),
                    line: Some(line),
                    excerpt: "••••••••".to_string(),
                });
            }
        }
    }
}

fn is_library_or_test(file: &str) -> bool {
    const FOLDERS: [&str; 10] = [
        "node_modules",
        "vendor",
        "site-packages",
        ".venv",
        "test",
        "tests",
        "__tests__",
        "fixtures",
        "spec",
        "testdata",
    ];
    let mut parts: Vec<&str> = file.split('/').collect();
    let name = parts.pop().unwrap_or_default();
    parts.iter().any(|part| FOLDERS.contains(part))
        || [".test.", ".spec.", "_test.", ".min."].iter().any(|sign| name.contains(sign))
        || name.starts_with("test_")
}

/// Documentation is full of made-up keys.
fn is_example(secret: &str) -> bool {
    const SIGNS: [&str; 14] = [
        "example",
        "xxxx",
        "your",
        "placeholder",
        "changeme",
        "dummy",
        "fake",
        "sample",
        "redacted",
        "12345678",
        "abcdefgh",
        "password",
        "secret",
        "0000000",
    ];
    let lower = secret.to_lowercase();
    let different: HashSet<char> = lower.chars().collect();
    SIGNS.iter().any(|sign| lower.contains(sign))
        || different.len() < 6
        || ["$", "{", "[", "*", "…", "..."].iter().any(|sign| secret.contains(sign))
}

/// Tells `f3K9x…` from a name such as `load_from_settings`.
fn is_random(secret: &str, title: &str) -> bool {
    let has_digit = secret.chars().any(|c| c.is_ascii_digit());
    let has_letter = secret.chars().any(|c| c.is_ascii_alphabetic());
    // People choose the passwords in addresses, so those need not look random.
    let digits = secret.chars().filter(char::is_ascii_digit).count();
    has_digit && has_letter && (title.starts_with("Password") || digits >= 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(text: &str) -> Vec<String> {
        let mut findings = Vec::new();
        check_text("a.md", text, &mut findings);
        findings.into_iter().map(|found| found.title).collect()
    }

    /// Joined here, so that no scanner takes this file for a leak.
    fn key(start: &str, length: usize) -> String {
        let random = "q7Zt2Lm9Xc4Vb8Nk1Rw6Ys3Pd5Hf0Jg".repeat(3);
        format!("{start}{}", &random[..length])
    }

    #[test]
    fn finds_well_known_keys() {
        let upper = key("", 31).to_uppercase();
        for (text, title) in [
            (format!("AKIA{}", &upper[..16]), "AWS key"),
            (key("ghp_", 36), "GitHub key"),
            (key("github_pat_", 70), "GitHub key"),
            (key("glpat-", 20), "GitLab key"),
            (key("sk-ant-api03-", 60), "Anthropic key"),
            (key("sk-proj-", 60), "OpenAI key"),
            (key("AIza", 35), "Google key"),
            (key("xoxb-", 40), "Slack key"),
            (key("sk_live_", 24), "Stripe key"),
            (key("npm_", 36), "npm key"),
            (key("hf_", 34), "Hugging Face key"),
            (key("-----BEGIN RSA PRIVATE KEY-----\n", 64), "Private key"),
            (format!("postgres://me:{}@db.host/x", key("", 12)), "Password inside an address"),
            (format!("API_KEY=\"{}\"", key("", 24)), "Looks like a password or key"),
            (format!("  \"client_secret\": \"{}\",", key("", 30)), "Looks like a password or key"),
        ] {
            assert_eq!(titles(&format!("Use this:\n{text}\n")), [title], "{text}");
        }
    }

    #[test]
    fn leaves_examples_and_code_alone() {
        for text in [
            "AKIAIOSFODNN7EXAMPLE",
            "ghp_xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            "api_key = os.environ[\"MY_API_KEY\"]",
            "api_key: process.env.OPENAI_API_KEY_2024_PRODUCTION",
            "token = load_token_from_settings_file",
            "postgres://user:password@localhost/db",
            "postgres://user:${DB_PASSWORD}@localhost/db",
            "-----BEGIN PRIVATE KEY-----\n...\n-----END PRIVATE KEY-----",
            "max_tokens: 20000",
            "password: YOUR_PASSWORD_GOES_HERE_123",
        ] {
            assert!(titles(text).is_empty(), "{text}: {:?}", titles(text));
        }
    }

    #[test]
    fn only_real_keys_count_in_libraries_and_tests() {
        let titles_in = |file: &str, text: &str| {
            let mut findings = Vec::new();
            check_text(file, text, &mut findings);
            findings.len()
        };
        let guess = format!("password: \"{}\"", key("", 24));
        let real = key("ghp_", 36);
        assert_eq!(titles_in("scripts/run.py", &guess), 1);
        for file in ["node_modules/a/index.js", "test/a.ts", "src/a.test.ts", "test_a.py"] {
            assert_eq!((titles_in(file, &guess), titles_in(file, &real)), (0, 1), "{file}");
        }
    }

    #[test]
    fn says_where_but_never_what() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir_all(folder.path().join("notes")).unwrap();
        let secret = key("ghp_", 36);
        fs::write(folder.path().join("notes/setup.md"), format!("One\nTwo {secret}\n")).unwrap();
        fs::write(folder.path().join("logo.png"), format!("\0{secret}")).unwrap();
        let findings = check(folder.path());
        assert_eq!(findings.len(), 1);
        assert_eq!((findings[0].file.as_str(), findings[0].line), ("notes/setup.md", Some(2)));
        assert!(!format!("{findings:?}").contains(&secret[4..12]));
    }
}
