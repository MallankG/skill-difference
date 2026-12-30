//! What is popular on skills.sh right now, also sorted by what people use it
//! for, such as design or marketing.
//!
//! skills.sh no longer has a list of trending skills, but it tells how often a
//! skill was installed in each of the last weeks. We compare the last two weeks
//! with the two before.
//!
//! It has no groups by use either. So a skill belongs to a group when a word of
//! its name or its repository says so. This is a help for looking around, and
//! some skills end up in no group.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::app::App;
use crate::catalog::{self, Catalog};
use crate::error::{Error, Result};
use crate::finder::words;
use crate::market::{self, MarketSkill, Popular};

/// How much of the list of most installed skills we read. A page has 200.
const PAGES: usize = 10;
/// Below this, a few installs more would already look like a big change.
const MIN_RECENT: u64 = 500;
/// One repository should not fill the whole list.
const MAX_OF_ONE_SOURCE: usize = 2;
const MAX_TRENDING: usize = 12;
/// How many skills each group shows on the first page.
const MAX_ON_CARD: usize = 4;
const MAX_POPULAR: usize = 40;
/// The boards change slowly, and moving between screens should be quick.
const FRESH: Duration = Duration::from_secs(10 * 60);

pub struct UseCase {
    pub id: &'static str,
    /// Any of these words puts a skill into the group.
    words: &'static [&'static str],
    /// But none of these, because the word then means something else.
    unless: &'static [&'static str],
    /// What to ask skills.sh for more.
    searches: &'static [&'static str],
}

pub const USE_CASES: &[UseCase] = &[
    UseCase {
        id: "development",
        words: &[
            "react",
            "nextjs",
            "vue",
            "svelte",
            "angular",
            "typescript",
            "javascript",
            "python",
            "rust",
            "golang",
            "swift",
            "swiftui",
            "kotlin",
            "flutter",
            "expo",
            "native",
            "node",
            "api",
            "backend",
            "frontend",
            "fullstack",
            "git",
            "commit",
            "refactor",
            "debugging",
            "architecture",
            "code",
            "coding",
            "developer",
            "development",
            "supabase",
            "postgres",
            "database",
            "tdd",
        ],
        unless: &["site", "notion"],
        searches: &["react", "backend", "code review", "debugging"],
    },
    UseCase {
        id: "design",
        words: &[
            "design",
            "designer",
            "ui",
            "ux",
            "figma",
            "tailwind",
            "shadcn",
            "css",
            "animation",
            "motion",
            "typography",
            "brand",
            "canvas",
            "icon",
            "theme",
            "interface",
            "layout",
        ],
        unless: &[
            "codebase",
            "api",
            "system",
            "software",
            "doc",
            "mermaid",
            "json",
            "database",
            "architecture",
            "experiment",
        ],
        searches: &["design", "ui", "figma", "animation"],
    },
    UseCase {
        id: "marketing",
        words: &[
            "marketing",
            "seo",
            "ads",
            "ad",
            "copywriting",
            "social",
            "campaign",
            "landing",
            "cro",
            "growth",
            "instagram",
            "linkedin",
            "twitter",
            "tiktok",
            "newsletter",
            "email",
            "launch",
            "audience",
            "geo",
        ],
        unless: &["cloudflare", "service", "resend"],
        searches: &["marketing", "seo", "copywriting", "social media"],
    },
    UseCase {
        id: "writing",
        words: &[
            "writing",
            "writer",
            "write",
            "docs",
            "documentation",
            "blog",
            "article",
            "humanizer",
            "editing",
            "editor",
            "grammar",
            "translate",
            "translation",
            "readme",
            "story",
            "book",
        ],
        unless: &["skills", "skill", "code", "tests", "plans", "grill"],
        searches: &["writing", "documentation", "blog", "translate"],
    },
    UseCase {
        id: "office",
        words: &[
            "pdf",
            "docx",
            "pptx",
            "xlsx",
            "slides",
            "slide",
            "spreadsheet",
            "presentation",
            "excel",
            "powerpoint",
            "word",
            "notion",
            "sheets",
            "calendar",
            "gmail",
            "obsidian",
        ],
        unless: &[],
        searches: &["pdf", "slides", "xlsx", "docx"],
    },
    UseCase {
        id: "data",
        words: &[
            "data",
            "analytics",
            "analysis",
            "sql",
            "bigquery",
            "visualization",
            "chart",
            "charts",
            "dashboard",
            "llm",
            "rag",
            "ml",
            "prompt",
            "model",
            "research",
            "embedding",
            "langchain",
            "huggingface",
        ],
        unless: &["customer", "market"],
        searches: &["data analysis", "analytics", "llm", "research"],
    },
    UseCase {
        id: "testing",
        words: &[
            "test",
            "testing",
            "qa",
            "playwright",
            "e2e",
            "vitest",
            "jest",
            "tdd",
            "cypress",
            "debugging",
            "browser",
        ],
        unless: &["ab"],
        searches: &["testing", "playwright", "tdd", "qa"],
    },
    UseCase {
        id: "cloud",
        words: &[
            "deploy",
            "deployment",
            "docker",
            "kubernetes",
            "aws",
            "azure",
            "gcp",
            "cloud",
            "cloudflare",
            "terraform",
            "devops",
            "ci",
            "cicd",
            "monitoring",
            "observability",
            "vercel",
            "serverless",
            "workers",
        ],
        unless: &["react", "composition", "design", "optimize"],
        searches: &["deployment", "docker", "aws", "terraform"],
    },
    UseCase {
        id: "security",
        words: &[
            "security",
            "secure",
            "vulnerability",
            "pentest",
            "auth",
            "authentication",
            "threat",
            "owasp",
            "privacy",
            "compliance",
        ],
        unless: &[],
        searches: &["security", "authentication", "vulnerability"],
    },
    UseCase {
        id: "media",
        words: &[
            "video", "image", "images", "audio", "remotion", "music", "photo", "podcast", "speech",
            "voice", "youtube", "ffmpeg", "3d", "threejs", "game",
        ],
        unless: &[],
        searches: &["video", "image", "audio", "remotion"],
    },
    UseCase {
        id: "business",
        words: &[
            "product",
            "prd",
            "sales",
            "finance",
            "financial",
            "invoice",
            "meeting",
            "strategy",
            "roadmap",
            "jira",
            "startup",
            "legal",
            "contract",
            "hr",
            "customer",
            "pricing",
            "stakeholder",
            "brainstorming",
            "planning",
        ],
        unless: &["design", "video"],
        searches: &["product manager", "sales", "finance", "meeting"],
    },
];

#[derive(Debug, Clone, Serialize)]
pub struct Listed {
    #[serde(flatten)]
    pub skill: MarketSkill,
    /// Its page on skills.sh.
    pub page: String,
    /// Installs in the last two weeks, where we know them.
    pub recent: Option<u64>,
    /// Grows faster than the others now.
    pub is_trending: bool,
    pub installed_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Group {
    pub id: &'static str,
    pub skills: Vec<Listed>,
}

#[derive(Debug, Serialize)]
pub struct Trends {
    pub trending: Vec<Listed>,
    /// The most installed ones of all time.
    pub popular: Vec<Listed>,
    pub use_cases: Vec<Group>,
}

#[derive(Debug, Serialize)]
pub struct OneUseCase {
    pub trending: Vec<Listed>,
    pub popular: Vec<Listed>,
}

trait Web: Sync {
    fn popular(&self, page: usize) -> Result<Vec<Popular>>;
    fn search(&self, query: &str) -> Result<Vec<MarketSkill>>;
}

/// Answers of skills.sh, by what was asked.
struct Known<Question, Answer>(LazyLock<Mutex<HashMap<Question, (Instant, Answer)>>>);

static PAGES_READ: Known<usize, Vec<Popular>> = Known(LazyLock::new(Mutex::default));
static SEARCHES: Known<String, Vec<MarketSkill>> = Known(LazyLock::new(Mutex::default));

impl<Question: Eq + Hash, Answer: Clone> Known<Question, Answer> {
    fn or(&self, question: Question, ask: impl FnOnce() -> Result<Answer>) -> Result<Answer> {
        let known = || self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((at, answer)) = known().get(&question)
            && at.elapsed() < FRESH
        {
            return Ok(answer.clone());
        }
        // The lock is free while we wait for the answer.
        let answer = ask()?;
        known().insert(question, (Instant::now(), answer.clone()));
        Ok(answer)
    }
}

impl Web for App {
    fn popular(&self, page: usize) -> Result<Vec<Popular>> {
        PAGES_READ.or(page, || market::popular(self, page))
    }

    fn search(&self, query: &str) -> Result<Vec<MarketSkill>> {
        SEARCHES.or(query.to_string(), || market::search(self, query))
    }
}

/// The first page: what grows fast, and a few skills for each use.
pub fn trends(app: &App) -> Result<Trends> {
    trends_with(app, app)
}

fn trends_with(app: &App, web: &dyn Web) -> Result<Trends> {
    let list = Lister { catalog: catalog::read(app)?, board: Board::read(web)? };
    let mut everything = list.board.trending();
    everything.extend(list.board.all());
    let use_cases = USE_CASES
        .iter()
        .map(|one| {
            let fitting: Vec<_> =
                everything.iter().filter(|skill| one.has(skill)).cloned().collect();
            Group { id: one.id, skills: list.rows(few_of_each(fitting), MAX_ON_CARD) }
        })
        .collect();
    Ok(Trends {
        trending: list.rows(few_of_each(list.board.trending()), MAX_TRENDING),
        popular: list.rows(list.board.all(), MAX_TRENDING),
        use_cases,
    })
}

/// Everything we find for one use, such as `design`.
pub fn use_case(app: &App, id: &str) -> Result<OneUseCase> {
    use_case_with(app, app, id)
}

fn use_case_with(app: &App, web: &dyn Web, id: &str) -> Result<OneUseCase> {
    let one = USE_CASES
        .iter()
        .find(|one| one.id == id)
        .ok_or_else(|| Error::not_found("There is no such use case."))?;
    let (board, searched) = std::thread::scope(|scope| {
        let board = scope.spawn(|| Board::read(web));
        let asked: Vec<_> =
            one.searches.iter().map(|query| scope.spawn(move || web.search(query))).collect();
        let found: Vec<_> = asked.into_iter().map(finished).collect();
        (finished(board), found)
    });
    // Either of the two is enough to show something.
    let has_search = searched.iter().any(Result::is_ok);
    let board = match board {
        Ok(board) => board,
        Err(_) if has_search => Board::default(),
        Err(error) => return Err(error),
    };
    let list = Lister { catalog: catalog::read(app)?, board };
    let mut trending = list.board.trending();
    trending.retain(|skill| one.has(skill));
    let mut popular = list.board.all();
    popular.extend(searched.into_iter().flatten().flatten());
    popular.retain(|skill| one.has(skill));
    popular.sort_by_key(|skill| std::cmp::Reverse(skill.installs));
    Ok(OneUseCase {
        trending: list.rows(few_of_each(trending), MAX_TRENDING),
        popular: list.rows(popular, MAX_POPULAR),
    })
}

fn finished<T>(thread: std::thread::ScopedJoinHandle<'_, Result<T>>) -> Result<T> {
    thread.join().unwrap_or_else(|_| Err(Error::invalid("The search failed.")))
}

/// Keeps the order, and drops repeats and what one repository has too much of.
fn few_of_each(skills: Vec<MarketSkill>) -> Vec<MarketSkill> {
    let mut seen = HashSet::new();
    let mut of_source: HashMap<String, usize> = HashMap::new();
    skills
        .into_iter()
        .filter(|skill| {
            seen.insert(skill.id.clone()) && {
                let count = of_source.entry(skill.source.clone()).or_default();
                *count += 1;
                *count <= MAX_OF_ONE_SOURCE
            }
        })
        .collect()
}

/// The most installed skills, and which of them grow.
#[derive(Default)]
struct Board {
    skills: Vec<Popular>,
    /// Places in `skills`, the fastest first.
    growing: Vec<usize>,
}

impl Board {
    /// One missing page is no reason to show nothing.
    fn read(web: &dyn Web) -> Result<Self> {
        let pages: Vec<Result<Vec<Popular>>> = std::thread::scope(|scope| {
            let asked: Vec<_> =
                (0..PAGES).map(|page| scope.spawn(move || web.popular(page))).collect();
            asked.into_iter().map(finished).collect()
        });
        if pages.iter().all(Result::is_err) {
            return pages.into_iter().collect::<Result<Vec<_>>>().map(|_| Self::default());
        }
        let mut seen = HashSet::new();
        let mut skills: Vec<_> = pages.into_iter().flatten().flatten().collect();
        skills.retain(|one| seen.insert(one.skill.id.clone()));
        skills.sort_by_key(|one| std::cmp::Reverse(one.skill.installs));
        Ok(Self { growing: growing(&skills), skills })
    }

    fn all(&self) -> Vec<MarketSkill> {
        self.skills.iter().map(|one| one.skill.clone()).collect()
    }

    fn trending(&self) -> Vec<MarketSkill> {
        self.growing.iter().map(|&at| self.skills[at].skill.clone()).collect()
    }
}

/// Installs of the last two weeks, and of the two before. The newest week may
/// have just begun, so one week alone would say little.
fn two_and_two(weeks: &[u64]) -> Option<(u64, u64)> {
    let [.., a, b, c, d] = weeks else { return None };
    Some((c.saturating_add(*d), a.saturating_add(*b)))
}

/// The skills that grow faster than all of them together, so a quiet holiday
/// week does not empty the list. A big skill comes before a small one that
/// grows as fast.
fn growing(skills: &[Popular]) -> Vec<usize> {
    let known: Vec<_> = skills
        .iter()
        .enumerate()
        .filter_map(|(at, one)| two_and_two(&one.weeks).map(|(new, old)| (at, new, old)))
        .collect();
    // Something added to both keeps a jump from 1 to 10 from being the best.
    let growth = |new: f64, old: f64| (new + 1_000.0) / (old + 1_000.0);
    let sum = |pick: fn(&(usize, u64, u64)) -> u64| known.iter().map(|one| pick(one) as f64).sum();
    let usual = growth(sum(|one| one.1), sum(|one| one.2));
    let mut found: Vec<(usize, f64)> = known
        .iter()
        .filter(|(_, new, _)| *new >= MIN_RECENT)
        .map(|&(at, new, old)| (at, new as f64, growth(new as f64, old as f64)))
        .filter(|(_, _, growth)| *growth > usual)
        .map(|(at, new, growth)| (at, growth * new.log10()))
        .collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found.into_iter().map(|(at, _)| at).collect()
}

impl UseCase {
    fn has(&self, skill: &MarketSkill) -> bool {
        let repo = skill.source.split('/').next_back().unwrap_or_default();
        let name = words::split(&skill.name);
        // `marketingskills` is the repository of somebody's marketing skills.
        let repo: Vec<String> = words::split(repo)
            .iter()
            .map(|word| {
                word.strip_suffix("skills").or(word.strip_suffix("skill")).unwrap_or(word).into()
            })
            .collect();
        let is_in = |list: &[&str], about: &[String]| {
            list.iter().any(|word| about.iter().any(|one| one == word))
        };
        !is_in(self.unless, &name) && (is_in(self.words, &name) || is_in(self.words, &repo))
    }
}

/// Turns answers into rows for the page.
struct Lister {
    catalog: Catalog,
    board: Board,
}

impl Lister {
    fn rows(&self, skills: Vec<MarketSkill>, limit: usize) -> Vec<Listed> {
        let mut seen = HashSet::new();
        skills
            .into_iter()
            .filter(|skill| seen.insert(skill.id.clone()))
            .take(limit)
            .map(|skill| {
                let at = self.board.skills.iter().position(|one| one.skill.id == skill.id);
                Listed {
                    page: format!("https://skills.sh/{}", skill.id),
                    recent: at
                        .and_then(|at| two_and_two(&self.board.skills[at].weeks))
                        .map(|(new, _)| new),
                    is_trending: at.is_some_and(|at| self.board.growing.contains(&at)),
                    installed_id: self.catalog.installed_from(&skill),
                    skill,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Code;

    #[derive(Default)]
    struct Pretend {
        boards_down: bool,
        search_down: bool,
    }

    fn skill(source: &str, name: &str, installs: u64) -> MarketSkill {
        MarketSkill {
            id: format!("{source}/{name}"),
            name: name.into(),
            source: source.into(),
            installs,
            from: format!("{source}@{name}"),
        }
    }

    impl Web for Pretend {
        fn popular(&self, page: usize) -> Result<Vec<Popular>> {
            if self.boards_down {
                return Err(Error::new(Code::Network, "Could not reach skills.sh."));
            }
            let one = |source, name, installs, weeks: [u64; 4]| Popular {
                skill: skill(source, name, installs),
                weeks: weeks.into(),
            };
            Ok(match page {
                0 => vec![
                    one("x/marketingskills", "pages", 90_000, [9_000, 9_000, 7_000, 3_000]),
                    one("e/f", "figma", 80_000, [8_000, 8_000, 6_000, 3_000]),
                ],
                1 => vec![
                    one("a/b", "new-ui", 9_000, [0, 0, 6_000, 3_000]),
                    one("c/d", "cooking", 8_000, [1_000, 1_000, 2_000, 2_000]),
                    one("c/d", "tiny", 100, [0, 0, 0, 100]),
                ],
                _ => Vec::new(),
            })
        }

        fn search(&self, _: &str) -> Result<Vec<MarketSkill>> {
            if self.search_down {
                return Err(Error::new(Code::Network, "Could not reach skills.sh."));
            }
            Ok(vec![skill("g/h", "ux-review", 85_000), skill("g/h", "unrelated", 90_000)])
        }
    }

    fn app() -> (tempfile::TempDir, App) {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        (home, app)
    }

    fn names(skills: &[Listed]) -> Vec<&str> {
        skills.iter().map(|one| one.skill.name.as_str()).collect()
    }

    #[test]
    fn the_first_page_sorts_the_boards_by_use() {
        let (_home, app) = app();
        let found = trends_with(&app, &Pretend::default()).unwrap();
        assert_eq!(names(&found.trending), ["new-ui", "cooking"]);
        assert_eq!(names(&found.popular), ["pages", "figma", "new-ui", "cooking", "tiny"]);
        assert_eq!(found.trending[0].recent, Some(9_000));
        let group = |id: &str| found.use_cases.iter().find(|one| one.id == id).unwrap();
        assert_eq!(names(&group("design").skills), ["new-ui", "figma"]);
        assert_eq!(names(&group("marketing").skills), ["pages"]);
        assert!(group("design").skills[0].is_trending && !group("design").skills[1].is_trending);
        assert!(group("security").skills.is_empty());
    }

    #[test]
    fn one_use_case_also_searches() {
        let (_home, app) = app();
        let found = use_case_with(&app, &Pretend::default(), "design").unwrap();
        assert_eq!(names(&found.trending), ["new-ui"]);
        assert_eq!(names(&found.popular), ["ux-review", "figma", "new-ui"]);
        assert_eq!(found.popular[0].recent, None);
        let web = Pretend { boards_down: true, ..Pretend::default() };
        assert_eq!(names(&use_case_with(&app, &web, "design").unwrap().popular), ["ux-review"]);
        let web = Pretend { search_down: true, ..Pretend::default() };
        assert_eq!(
            names(&use_case_with(&app, &web, "design").unwrap().popular),
            ["figma", "new-ui"]
        );
        let web = Pretend { boards_down: true, search_down: true };
        assert_eq!(use_case_with(&app, &web, "design").unwrap_err().code, Code::Network);
        assert_eq!(use_case_with(&app, &web, "x").unwrap_err().code, Code::NotFound);
        assert_eq!(trends_with(&app, &web).unwrap_err().code, Code::Network);
    }
    #[test]
    fn a_word_with_another_meaning_does_not_count() {
        let design = USE_CASES.iter().find(|one| one.id == "design").unwrap();
        assert!(design.has(&skill("a/b", "web-design-guidelines", 1)));
        assert!(!design.has(&skill("a/b", "codebase-design", 1)));
    }

    #[test]
    fn one_repository_does_not_fill_the_list() {
        let many = (0..5).map(|n| skill("a/b", &format!("s{n}"), 1)).collect();
        assert_eq!(few_of_each(many).len(), MAX_OF_ONE_SOURCE);
    }
}
