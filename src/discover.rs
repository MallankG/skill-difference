//! What is popular on skills.sh right now, also sorted by what people use it
//! for, such as design or marketing.
//!
//! skills.sh has no such groups. So a skill belongs to a group when a word of
//! its name or its repository says so. This is a help for looking around, and
//! some skills end up in no group.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::app::App;
use crate::catalog::{self, Catalog};
use crate::error::{Error, Result};
use crate::finder::words;
use crate::market::{self, MarketSkill};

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
        searches: &["security", "authentication", "vulnerability"],
    },
    UseCase {
        id: "media",
        words: &[
            "video", "image", "images", "audio", "remotion", "music", "photo", "podcast", "speech",
            "voice", "youtube", "ffmpeg", "3d", "threejs", "game",
        ],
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
        searches: &["product manager", "sales", "finance", "meeting"],
    },
];

#[derive(Debug, Clone, Serialize)]
pub struct Listed {
    #[serde(flatten)]
    pub skill: MarketSkill,
    /// Its page on skills.sh.
    pub page: String,
    /// On the list of skills that grow fast now.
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
    fn board(&self, name: &str) -> Result<Vec<MarketSkill>>;
    fn search(&self, query: &str) -> Result<Vec<MarketSkill>>;
}

type Answers = HashMap<String, (Instant, Vec<MarketSkill>)>;

/// Answers of skills.sh, by what was asked.
static KNOWN: LazyLock<Mutex<Answers>> = LazyLock::new(Mutex::default);

fn remember(
    question: String,
    ask: impl FnOnce() -> Result<Vec<MarketSkill>>,
) -> Result<Vec<MarketSkill>> {
    let known = || KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((at, skills)) = known().get(&question)
        && at.elapsed() < FRESH
    {
        return Ok(skills.clone());
    }
    // The lock is free while we wait for the answer.
    let skills = ask()?;
    known().insert(question, (Instant::now(), skills.clone()));
    Ok(skills)
}

impl Web for App {
    fn board(&self, name: &str) -> Result<Vec<MarketSkill>> {
        remember(format!("board {name}"), || market::board(self, name))
    }

    fn search(&self, query: &str) -> Result<Vec<MarketSkill>> {
        remember(format!("search {query}"), || market::search(self, query))
    }
}

/// The first page: what grows fast, and a few skills for each use.
pub fn trends(app: &App) -> Result<Trends> {
    trends_with(app, app)
}

fn trends_with(app: &App, web: &dyn Web) -> Result<Trends> {
    let boards = Boards::read(web)?;
    let list = Lister { catalog: catalog::read(app)?, trending: boards.trending_ids() };
    let mut everything = boards.trending.clone();
    everything.extend(boards.all.clone());
    let use_cases = USE_CASES
        .iter()
        .map(|one| Group { id: one.id, skills: list.first(&everything, MAX_ON_CARD, one.test()) })
        .collect();
    Ok(Trends {
        trending: list.first(&boards.trending, MAX_TRENDING, |_| true),
        popular: list.first(&boards.all, MAX_TRENDING, |_| true),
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
    let (boards, searched) = std::thread::scope(|scope| {
        let boards = scope.spawn(|| Boards::read(web));
        let asked: Vec<_> =
            one.searches.iter().map(|query| scope.spawn(move || web.search(query))).collect();
        let found: Vec<_> = asked.into_iter().map(finished).collect();
        (finished(boards), found)
    });
    // Either of the two is enough to show something.
    let has_search = searched.iter().any(Result::is_ok);
    let boards = match boards {
        Ok(boards) => boards,
        Err(_) if has_search => Boards::default(),
        Err(error) => return Err(error),
    };
    let list = Lister { catalog: catalog::read(app)?, trending: boards.trending_ids() };
    let mut popular = boards.all.clone();
    popular.extend(searched.into_iter().flatten().flatten());
    popular.sort_by_key(|skill| std::cmp::Reverse(skill.installs));
    Ok(OneUseCase {
        trending: list.first(&boards.trending, MAX_TRENDING, one.test()),
        popular: list.first(&popular, MAX_POPULAR, one.test()),
    })
}

fn finished<T>(thread: std::thread::ScopedJoinHandle<'_, Result<T>>) -> Result<T> {
    thread.join().unwrap_or_else(|_| Err(Error::invalid("The search failed.")))
}

#[derive(Default)]
struct Boards {
    /// What grows fast. Two boards of skills.sh together.
    trending: Vec<MarketSkill>,
    all: Vec<MarketSkill>,
}

impl Boards {
    /// One missing board is no reason to show nothing.
    fn read(web: &dyn Web) -> Result<Self> {
        let [trending, hot, all] = std::thread::scope(|scope| {
            ["trending", "hot", "all"]
                .map(|name| scope.spawn(move || web.board(name)))
                .map(finished)
        });
        let all = match all {
            Err(error) if trending.is_err() && hot.is_err() => return Err(error),
            all => all.unwrap_or_default(),
        };
        let mut growing = trending.unwrap_or_default();
        growing.extend(hot.unwrap_or_default());
        Ok(Self { trending: growing, all })
    }

    fn trending_ids(&self) -> HashSet<String> {
        self.trending.iter().map(|skill| skill.id.clone()).collect()
    }
}

impl UseCase {
    fn test(&self) -> impl Fn(&MarketSkill) -> bool {
        |skill| {
            let repo = skill.source.split('/').next_back().unwrap_or_default();
            let mut about = words::split(&skill.name);
            // `marketingskills` is the repository of somebody's marketing skills.
            about.extend(words::split(repo).iter().map(|word| {
                word.strip_suffix("skills").or(word.strip_suffix("skill")).unwrap_or(word).into()
            }));
            self.words.iter().any(|word| about.iter().any(|one| one == word))
        }
    }
}

/// Turns answers into rows for the page.
struct Lister {
    catalog: Catalog,
    trending: HashSet<String>,
}

impl Lister {
    fn first(
        &self,
        skills: &[MarketSkill],
        limit: usize,
        fits: impl Fn(&MarketSkill) -> bool,
    ) -> Vec<Listed> {
        let mut seen = HashSet::new();
        skills
            .iter()
            .filter(|skill| fits(skill) && seen.insert(skill.id.clone()))
            .take(limit)
            .map(|skill| Listed {
                page: format!("https://skills.sh/{}", skill.id),
                is_trending: self.trending.contains(&skill.id),
                installed_id: self.catalog.installed_from(skill),
                skill: skill.clone(),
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
        fn board(&self, name: &str) -> Result<Vec<MarketSkill>> {
            if self.boards_down {
                return Err(Error::new(Code::Network, "Could not reach skills.sh."));
            }
            Ok(match name {
                "trending" => vec![skill("a/b", "new-ui", 50), skill("c/d", "cooking", 40)],
                "hot" => vec![skill("a/b", "new-ui", 50)],
                _ => vec![skill("x/marketingskills", "pages", 900), skill("e/f", "figma", 800)],
            })
        }

        fn search(&self, _: &str) -> Result<Vec<MarketSkill>> {
            if self.search_down {
                return Err(Error::new(Code::Network, "Could not reach skills.sh."));
            }
            Ok(vec![skill("g/h", "ux-review", 5_000), skill("g/h", "unrelated", 9_000)])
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
        assert_eq!(names(&found.popular), ["pages", "figma"]);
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
        assert_eq!(names(&found.popular), ["ux-review", "figma"]);
        let web = Pretend { boards_down: true, ..Pretend::default() };
        assert_eq!(names(&use_case_with(&app, &web, "design").unwrap().popular), ["ux-review"]);
        let web = Pretend { search_down: true, ..Pretend::default() };
        assert_eq!(names(&use_case_with(&app, &web, "design").unwrap().popular), ["figma"]);
        let web = Pretend { boards_down: true, search_down: true };
        assert_eq!(use_case_with(&app, &web, "design").unwrap_err().code, Code::Network);
        assert_eq!(use_case_with(&app, &web, "x").unwrap_err().code, Code::NotFound);
        assert_eq!(trends_with(&app, &web).unwrap_err().code, Code::Network);
    }
}
