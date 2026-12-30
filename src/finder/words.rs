//! Turns "help me write tests for my React app" into words worth searching.
//!
//! This happens on this computer. Only the words that are left are sent to
//! skills.sh.

/// Words that say nothing about the subject.
const FILLERS: &[&str] = &[
    "a",
    "about",
    "add",
    "agent",
    "agents",
    "ai",
    "all",
    "also",
    "am",
    "an",
    "and",
    "any",
    "are",
    "as",
    "at",
    "be",
    "best",
    "better",
    "but",
    "by",
    "can",
    "could",
    "create",
    "do",
    "does",
    "for",
    "from",
    "get",
    "give",
    "good",
    "have",
    "help",
    "helps",
    "how",
    "i",
    "if",
    "in",
    "into",
    "is",
    "it",
    "its",
    "like",
    "make",
    "making",
    "me",
    "more",
    "my",
    "need",
    "new",
    "of",
    "on",
    "or",
    "our",
    "please",
    "should",
    "skill",
    "skills",
    "so",
    "some",
    "something",
    "that",
    "the",
    "their",
    "them",
    "there",
    "thing",
    "things",
    "this",
    "to",
    "tool",
    "tools",
    "up",
    "us",
    "use",
    "using",
    "want",
    "way",
    "we",
    "what",
    "when",
    "which",
    "who",
    "will",
    "with",
    "work",
    "working",
    "would",
    "write",
    "writing",
    "you",
    "your",
];

/// Other words for the same thing. The names of skills use the words on the
/// right more often.
const ALSO: &[(&str, &[&str])] = &[
    ("accessible", &["accessibility", "a11y"]),
    ("animation", &["motion"]),
    ("app", &["webapp", "application"]),
    ("bug", &["debugging"]),
    ("bugs", &["debugging"]),
    ("changelog", &["release"]),
    ("deploy", &["deployment"]),
    ("docs", &["documentation"]),
    ("excel", &["xlsx", "spreadsheet"]),
    ("faster", &["performance"]),
    ("interface", &["ui", "design"]),
    ("k8s", &["kubernetes"]),
    ("look", &["design"]),
    ("postgres", &["postgresql"]),
    ("powerpoint", &["pptx", "slides"]),
    ("presentation", &["pptx", "slides"]),
    ("prs", &["pull", "review"]),
    ("secure", &["security"]),
    ("slides", &["pptx", "presentation"]),
    ("slow", &["performance"]),
    ("speed", &["performance"]),
    ("spreadsheet", &["xlsx", "excel"]),
    ("test", &["testing"]),
    ("tests", &["testing"]),
    ("ui", &["design", "interface"]),
    ("word", &["docx"]),
];

/// Words that fit thousands of skills. They help to choose between two skills,
/// but do not say what the person is after.
const COMMON: &[&str] = &[
    "app",
    "application",
    "applications",
    "apps",
    "build",
    "building",
    "code",
    "coding",
    "computer",
    "file",
    "files",
    "page",
    "pages",
    "program",
    "project",
    "projects",
    "run",
    "simple",
    "site",
    "software",
    "user",
    "users",
    "web",
    "website",
];

const MAX_WORDS: usize = 8;
const MAX_WORD: usize = 40;
const MAX_SEARCHES: usize = 5;
/// What can follow a word without changing what it is about.
const ENDINGS: [&str; 8] = ["s", "es", "ed", "er", "ers", "ing", "ment", "js"];

/// The words that say what the person needs, each one once.
pub fn important(need: &str) -> Vec<String> {
    let all = split(need);
    // Someone who enters only "tools" does mean that word.
    if let [only] = all.as_slice()
        && only.chars().count() <= MAX_WORD
    {
        return vec![only.clone()];
    }
    let mut words = Vec::new();
    for word in all {
        let is_filler = FILLERS.contains(&word.as_str());
        if !is_filler && word.chars().count() <= MAX_WORD && !words.contains(&word) {
            words.push(word);
        }
    }
    words.truncate(MAX_WORDS);
    words
}

/// What to ask skills.sh. All words together come first, because they fit best.
pub fn searches(words: &[String]) -> Vec<String> {
    let mut searches: Vec<String> = Vec::new();
    let mut add = |search: String| {
        if !search.is_empty() && !searches.contains(&search) {
            searches.push(search);
        }
    };
    add(words.join(" "));
    if let Some(at) = words.iter().position(|word| !also(word).is_empty()) {
        let mut other = words.to_vec();
        other[at] = also(&words[at])[0].to_string();
        add(other.join(" "));
    }
    // Long words are usually more special than short ones.
    let mut single: Vec<&String> = words.iter().collect();
    single.sort_by_key(|word| std::cmp::Reverse(word.chars().count()));
    for word in single {
        // It would only find what the whole world installs.
        if is_common(word, words) {
            continue;
        }
        add(word.clone());
    }
    searches.truncate(MAX_SEARCHES);
    searches
}

/// Whether `word` says little next to the others.
pub fn is_common(word: &str, all: &[String]) -> bool {
    let common = |word: &str| COMMON.contains(&word);
    common(word) && !all.iter().all(|other| common(other))
}

/// Small words of a text. `C++` stays whole, and `Next.js` becomes `nextjs`,
/// which is how skills write it.
pub(crate) fn split(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '+' | '#')))
        .map(|word| word.trim_matches('.').replace(".js", "js"))
        .filter(|word| !word.is_empty())
        .collect()
}

/// Whether one of `texts` is about `word`, also in another form.
pub(crate) fn is_about(texts: &[String], word: &str) -> bool {
    std::iter::once(word)
        .chain(also(word).iter().copied())
        .any(|word| texts.iter().any(|text| same(text, word)))
}

fn also(word: &str) -> &'static [&'static str] {
    ALSO.iter().find(|(one, _)| *one == word).map_or(&[], |(_, others)| others)
}

/// `test` and `testing`, but not `form` and `format`.
fn same(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    // Chinese, Japanese and Thai have no spaces between words.
    if !short.is_ascii() {
        return long.contains(short);
    }
    if short.len() < 3 {
        return short == long;
    }
    if let Some(rest) = long.strip_prefix(short) {
        return rest.is_empty() || ENDINGS.contains(&rest);
    }
    // `write` and `writing`
    short.strip_suffix('e').and_then(|stem| long.strip_prefix(stem)) == Some("ing")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_words_that_matter() {
        assert_eq!(important("Help me write tests for my React app!"), ["tests", "react", "app"]);
        assert_eq!(important("Next.js, next.js and C++"), ["nextjs", "c++"]);
        assert!(important("can you help me with this?").is_empty());
        assert_eq!(important("网页设计"), ["网页设计"]);
    }

    #[test]
    fn asks_for_everything_first_and_then_for_parts() {
        let words = important("slow react pages");
        assert_eq!(
            searches(&words),
            ["slow react pages", "performance react pages", "react", "slow"]
        );
        assert_eq!(searches(&important("pdf")), ["pdf"]);
        // Words that fit everything are searched alone only when nothing else is there.
        assert_eq!(searches(&important("web page")), ["web page", "page", "web"]);
        assert!(searches(&[]).is_empty());
    }

    #[test]
    fn knows_other_forms_of_a_word() {
        let about = |text: &str, word: &str| is_about(&split(text), word);
        assert!(about("webapp-testing", "tests"));
        assert!(about("Writing docs", "write"));
        assert!(about("pptx", "slides"));
        assert!(about("nextjs-pages", "next"));
        assert!(about("用于网页设计的技能", "设计"));
        assert!(!about("format code", "form"));
        assert!(!about("going up", "go"));
    }
}
