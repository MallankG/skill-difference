//! Finds skills for something the person says in their own words.
//!
//! Three steps: look through the skills that are here already, search skills.sh
//! for the rest, and say what speaks for each result. The idea comes from
//! Vercel's `find-skills`. Nothing here installs anything.

mod repos;
mod uses;
pub(crate) mod words;

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::app::App;
use crate::catalog::{self, Catalog, Entry};
use crate::error::{Error, Result};
use crate::market::{self, MarketSkill};
use crate::projects;

pub use repos::Repo;
pub use uses::Use;

const MAX_NEED: usize = 500;
const MAX_YOURS: usize = 5;
const MAX_FOUND: usize = 30;
/// How many good skills to show for each thing a project uses.
const MAX_FOR_EACH: usize = 3;
/// GitHub is asked about the first few repositories only.
const MAX_REPOS: usize = 6;
/// Without any word of the person in its name, a result must be this near the
/// top of the answer.
const NEAR_TOP: usize = 10;

const FEW_INSTALLS: u64 = 100;

/// Companies and projects that publish skills under their own name on GitHub.
/// This says who made a skill. It does not say that the skill is safe.
const KNOWN_OWNERS: &[&str] = &[
    "anthropics",
    "apple",
    "aws",
    "awslabs",
    "browserbase",
    "cloudflare",
    "coinbase",
    "expo",
    "facebook",
    "figma",
    "firebase",
    "firecrawl",
    "flutter",
    "getsentry",
    "github",
    "google",
    "google-gemini",
    "google-labs-code",
    "googleworkspace",
    "hashicorp",
    "huggingface",
    "langchain-ai",
    "larksuite",
    "microsoft",
    "neondatabase",
    "netlify",
    "nuxt",
    "openai",
    "posthog",
    "prisma",
    "remotion-dev",
    "resend",
    "shadcn",
    "shopify",
    "stripe",
    "supabase",
    "sveltejs",
    "vercel",
    "vercel-labs",
    "wordpress",
];

/// A skill that is on this computer already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Yours {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// Agents that can use it now.
    pub agents: Vec<String>,
    pub is_off: bool,
    pub matched: Vec<String>,
}

/// A skill on skills.sh, with what we know about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Candidate {
    #[serde(flatten)]
    pub skill: MarketSkill,
    /// Its page on skills.sh.
    pub page: String,
    /// The person's words that its name is about.
    pub matched: Vec<String>,
    /// Published by an organization many people know.
    pub is_known: bool,
    /// Set when it is on this computer already.
    pub installed_id: Option<String>,
    /// `None` when GitHub did not answer, or was not asked.
    pub repo: Option<Repo>,
}

#[derive(Debug, Serialize)]
pub struct Found {
    pub words: Vec<String>,
    pub yours: Vec<Yours>,
    /// The best ones first.
    pub skills: Vec<Candidate>,
    /// Why skills.sh gave no answer. The person's own skills are still there.
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Ideas {
    pub uses: Vec<Use>,
    #[serde(flatten)]
    pub found: Found,
}

/// The two places on the internet that we ask. Tests bring their own answers.
trait Web: Sync {
    fn search(&self, query: &str) -> Result<Vec<MarketSkill>>;
    fn repos(&self, names: &[String]) -> HashMap<String, Repo>;
}

impl Web for App {
    fn search(&self, query: &str) -> Result<Vec<MarketSkill>> {
        market::search(self, query)
    }

    fn repos(&self, names: &[String]) -> HashMap<String, Repo> {
        repos::look_up(self, names)
    }
}

/// `need` is a sentence such as "write tests for my React app".
pub fn find(app: &App, need: &str) -> Result<Found> {
    find_with(app, app, need)
}

fn find_with(app: &App, web: &dyn Web, need: &str) -> Result<Found> {
    if need.chars().count() > MAX_NEED {
        return Err(Error::invalid("That is very long. Say it in one or two sentences."));
    }
    let words = words::important(need);
    if words.is_empty() {
        return Err(Error::invalid(
            "Say what you need in a few words, such as \"test my React app\".",
        ));
    }
    let catalog = catalog::read(app)?;
    let yours = yours(&catalog, &words, MAX_YOURS);
    let (answers, error) = search_all(web, &words::searches(&words));
    let mut skills = rank(answers, &words);
    skills.truncate(MAX_FOUND);
    finish(web, &catalog, &mut skills);
    Ok(Found { words, yours, skills, error })
}

/// Skills that fit what the project is made with. Only the names of those
/// tools are sent to skills.sh, never anything about the project.
pub fn ideas(app: &App, project_id: &str) -> Result<Ideas> {
    ideas_with(app, app, project_id)
}

fn ideas_with(app: &App, web: &dyn Web, project_id: &str) -> Result<Ideas> {
    let project = projects::find_saved(app, project_id)?;
    if !project.path.is_dir() {
        return Err(Error::not_found("The folder of this project is no longer there."));
    }
    let uses = uses::read(&project.path);
    let searches: Vec<String> = uses.iter().map(|one| one.search.clone()).collect();
    let catalog = catalog::read(app)?;

    let words: Vec<String> = uses.iter().map(|one| one.search.clone()).collect();
    let mut own: Vec<Yours> = Vec::new();
    let (answers, error) = search_all(web, &searches);
    let mut skills: Vec<Candidate> = Vec::new();
    for (at, search) in searches.iter().enumerate() {
        let about = words::split(search);
        for one in yours(&catalog, &about, MAX_FOR_EACH) {
            // Every word must fit: `react native` is not about plain React.
            if one.matched.len() == about.len() && own.iter().all(|other| other.id != one.id) {
                own.push(Yours { matched: vec![uses[at].name.clone()], ..one });
            }
        }
        let Some(answer) = answers.iter().find(|(query, _)| query == search) else { continue };
        let fitting = rank(vec![answer.clone()], &about).into_iter().filter(|skill| {
            skill.matched.len() == about.len()
                && skills.iter().all(|other| other.skill.id != skill.skill.id)
        });
        let best: Vec<Candidate> = fitting.take(MAX_FOR_EACH).collect();
        skills.extend(
            best.into_iter()
                .map(|skill| Candidate { matched: vec![uses[at].name.clone()], ..skill }),
        );
    }
    finish(web, &catalog, &mut skills);
    Ok(Ideas { uses, found: Found { words, yours: own, skills, error } })
}

type Answers = Vec<(String, Vec<MarketSkill>)>;

/// Asks everything at the same time. One failed search does not spoil the
/// others, so there is an error only when all of them failed.
fn search_all(web: &dyn Web, searches: &[String]) -> (Answers, Option<String>) {
    let results: Vec<(String, Result<Vec<MarketSkill>>)> = std::thread::scope(|scope| {
        let asked: Vec<_> =
            searches.iter().map(|query| (query, scope.spawn(move || web.search(query)))).collect();
        let answers = asked.into_iter().map(|(query, thread)| {
            let answer =
                thread.join().unwrap_or_else(|_| Err(Error::invalid("The search failed.")));
            (query.clone(), answer)
        });
        answers.collect()
    });
    let mut answers = Vec::new();
    let mut error = None;
    for (query, result) in results {
        match result {
            Ok(skills) => answers.push((query, skills)),
            Err(failure) => error = Some(failure.message),
        }
    }
    if !answers.is_empty() {
        error = None;
    }
    (answers, error)
}

/// The skills on this computer that are about the words, the best first.
fn yours(catalog: &Catalog, words: &[String], limit: usize) -> Vec<Yours> {
    let mut found: Vec<(usize, Yours)> =
        catalog.entries.iter().filter_map(|entry| your_skill(entry, words)).collect();
    // The sort keeps the order of equal ones, which is by name.
    found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    found.truncate(limit);
    found.into_iter().map(|(_, skill)| skill).collect()
}

fn your_skill(entry: &Entry, words: &[String]) -> Option<(usize, Yours)> {
    let name = words::split(&entry.skill.name);
    let about = words::split(entry.skill.description.as_deref().unwrap_or_default());
    let mut score = 0;
    let mut matched = Vec::new();
    for word in words {
        let points = match (words::is_about(&name, word), words::is_about(&about, word)) {
            (true, _) if words::is_common(word, words) => 1,
            (true, _) => 3,
            (false, true) if words::is_common(word, words) => 0,
            (false, true) => 1,
            (false, false) => continue,
        };
        score += points;
        matched.push(word.clone());
    }
    // One word somewhere in a long description means little when the person
    // said several.
    if score < words.len().min(3) || matched.is_empty() {
        return None;
    }
    let skill = Yours {
        id: entry.skill.id.clone(),
        name: entry.skill.name.clone(),
        description: entry.skill.description.clone(),
        agents: if entry.off_id.is_some() { Vec::new() } else { entry.skill.agents.clone() },
        is_off: entry.off_id.is_some(),
        matched,
    };
    Some((score, skill))
}

/// Joins the answers and puts the best first: the right words in the name
/// count most, then how many people installed it, then who made it.
fn rank(answers: Answers, words: &[String]) -> Vec<Candidate> {
    let mut found: HashMap<String, (f64, Candidate)> = HashMap::new();
    for (at, (_, skills)) in answers.into_iter().enumerate() {
        for (position, skill) in skills.into_iter().enumerate() {
            let candidate = new_candidate(skill, words);
            // The first search has all the words, so its order means the most.
            let is_near_top = at == 0 && position < NEAR_TOP;
            if candidate.matched.is_empty() && !is_near_top {
                continue;
            }
            let bonus = if is_near_top { 1.5 } else { 0.0 };
            let id = candidate.skill.id.clone();
            let (score, _) =
                found.entry(id).or_insert_with(|| (points(&candidate, words), candidate));
            *score += bonus;
        }
    }
    let mut found: Vec<(f64, Candidate)> = found.into_values().collect();
    found.sort_by(|(a, one), (b, other)| {
        b.total_cmp(a).then_with(|| one.skill.id.cmp(&other.skill.id))
    });
    // One repository can have a skill twice, and both would install the same.
    let mut seen = HashSet::new();
    found
        .into_iter()
        .map(|(_, candidate)| candidate)
        .filter(|one| seen.insert((one.skill.source.clone(), one.skill.name.clone())))
        .collect()
}

fn new_candidate(skill: MarketSkill, words: &[String]) -> Candidate {
    let name = [words::split(&skill.name), words::split(&skill.id)].concat();
    let owner = skill.source.split('/').next().unwrap_or_default().to_lowercase();
    Candidate {
        page: format!("https://skills.sh/{}", skill.id),
        matched: words.iter().filter(|word| words::is_about(&name, word)).cloned().collect(),
        is_known: KNOWN_OWNERS.contains(&owner.as_str()),
        installed_id: None,
        repo: None,
        skill,
    }
}

fn points(candidate: &Candidate, words: &[String]) -> f64 {
    let known = if candidate.is_known { 1.0 } else { 0.0 };
    let fits: f64 = candidate
        .matched
        .iter()
        .map(|word| if words::is_common(word, words) { 0.5 } else { 4.0 })
        .sum();
    // Hardly anybody has tried it, so a good name alone is not enough.
    let untried = if candidate.skill.installs < FEW_INSTALLS && known == 0.0 { 2.0 } else { 0.0 };
    // Ten times as many installs are worth one point.
    fits + (candidate.skill.installs as f64 + 1.0).log10() + known - untried
}

/// Adds what is here already, and what GitHub knows.
fn finish(web: &dyn Web, catalog: &Catalog, skills: &mut [Candidate]) {
    let mut names = Vec::new();
    for candidate in skills.iter_mut() {
        candidate.installed_id = catalog.installed_from(&candidate.skill);
        if !names.contains(&candidate.skill.source) && names.len() < MAX_REPOS {
            names.push(candidate.skill.source.clone());
        }
    }
    let repos = web.repos(&names);
    for candidate in skills.iter_mut() {
        candidate.repo = repos.get(&candidate.skill.source).cloned();
    }
    // Something nobody looks after should not come first.
    skills.sort_by_key(|candidate| candidate.repo.as_ref().is_some_and(|repo| repo.archived));
}

#[cfg(test)]
mod tests;
