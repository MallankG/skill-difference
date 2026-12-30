use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::*;
use crate::error::Code;
use crate::library::{self, Source, SourceKind};
use crate::projects::Kind;

/// Answers a search with every skill that has one of its words in the name.
#[derive(Default)]
struct Pretend {
    skills: Vec<MarketSkill>,
    repos: HashMap<String, Repo>,
    is_down: bool,
}

impl Web for Pretend {
    fn search(&self, query: &str) -> Result<Vec<MarketSkill>> {
        if self.is_down {
            return Err(Error::new(Code::Network, "Could not reach skills.sh."));
        }
        let fits = |skill: &&MarketSkill| query.split(' ').any(|word| skill.name.contains(word));
        Ok(self.skills.iter().filter(fits).cloned().collect())
    }

    fn repos(&self, _: &[String]) -> HashMap<String, Repo> {
        self.repos.clone()
    }
}

fn market(source: &str, name: &str, installs: u64) -> MarketSkill {
    MarketSkill {
        id: format!("{source}/{name}"),
        name: name.into(),
        source: source.into(),
        installs,
        from: format!("{source}@{name}"),
    }
}

fn app() -> (TempDir, App) {
    let home = TempDir::new().unwrap();
    let app = App::open(home.path()).unwrap();
    (home, app)
}

fn write_skill(folder: &Path, name: &str, description: &str) {
    fs::create_dir_all(folder).unwrap();
    let text = format!("---\nname: {name}\ndescription: {description}\n---\nHello\n");
    fs::write(folder.join("SKILL.md"), text).unwrap();
}

fn names(skills: &[Candidate]) -> Vec<&str> {
    skills.iter().map(|candidate| candidate.skill.name.as_str()).collect()
}

#[test]
fn the_best_fit_comes_first() {
    let (_home, app) = app();
    let web = Pretend {
        skills: vec![
            market("a/a", "react", 900_000),
            market("b/b", "react-testing", 200),
            market("vercel-labs/x", "react-testing", 200),
            market("c/c", "cooking", 5),
        ],
        ..Pretend::default()
    };
    let found = find_with(&app, &web, "help me write tests for React").unwrap();
    assert_eq!(found.words, ["tests", "react"]);
    let ids: Vec<&str> = found.skills.iter().map(|one| one.skill.id.as_str()).collect();
    assert_eq!(ids, ["vercel-labs/x/react-testing", "b/b/react-testing", "a/a/react"]);
    assert!(found.skills[0].is_known && !found.skills[1].is_known);
    assert_eq!(found.skills[0].matched, ["tests", "react"]);
    assert_eq!(found.skills[0].page, "https://skills.sh/vercel-labs/x/react-testing");
    assert_eq!(found.error, None);
}

#[test]
fn repositories_nobody_looks_after_go_last() {
    let (_home, app) = app();
    let old = Repo { stars: 9000, archived: true, pushed_at: None };
    let web = Pretend {
        skills: vec![market("a/a", "pdf", 900_000), market("b/b", "pdf-tools", 10)],
        repos: HashMap::from([("a/a".to_string(), old.clone())]),
        ..Pretend::default()
    };
    let found = find_with(&app, &web, "pdf").unwrap();
    assert_eq!(names(&found.skills), ["pdf-tools", "pdf"]);
    assert_eq!(found.skills[1].repo, Some(old));
}

#[test]
fn shows_your_own_skills_also_without_the_internet() {
    let (home, app) = app();
    let skills = home.path().join(".claude/skills");
    write_skill(&skills.join("house"), "house", "Tests a React app before a release");
    write_skill(&skills.join("react-tests"), "react-tests", "Runs them");
    write_skill(&skills.join("cake"), "cake", "React to the oven");
    let web = Pretend { is_down: true, ..Pretend::default() };
    let found = find_with(&app, &web, "tests for react").unwrap();
    let yours: Vec<&str> = found.yours.iter().map(|skill| skill.name.as_str()).collect();
    assert_eq!(yours, ["react-tests", "house"]);
    assert_eq!(found.yours[0].agents, ["claude-code"]);
    assert!(found.skills.is_empty());
    assert_eq!(found.error.as_deref(), Some("Could not reach skills.sh."));
}

#[test]
fn marks_what_is_installed_already() {
    let (home, app) = app();
    write_skill(&home.path().join("pdf"), "pdf", "Reads PDFs");
    let source = Source {
        kind: SourceKind::SkillsSh,
        url: Some("https://github.com/Anthropics/skills.git".into()),
        reference: None,
        subpath: Some("skills/pdf".into()),
        revision: None,
    };
    library::install(&app, &home.path().join("pdf"), None, source).unwrap();
    let web = Pretend {
        skills: vec![market("anthropics/skills", "pdf", 9), market("other/skills", "pdf", 5)],
        ..Pretend::default()
    };
    let found = find_with(&app, &web, "pdf").unwrap();
    assert_eq!(found.skills[0].installed_id.as_deref(), Some("lib:pdf"));
    assert_eq!(found.skills[1].installed_id, None);
}

#[test]
fn needs_a_real_question() {
    let (_home, app) = app();
    let web = Pretend::default();
    for need in ["", "can you help me", &"x".repeat(501)] {
        assert_eq!(find_with(&app, &web, need).unwrap_err().code, Code::Invalid, "{need}");
    }
}

#[test]
fn ideas_follow_what_the_project_is_made_with() {
    let (home, app) = app();
    let folder = home.path().join("shop");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("package.json"), r#"{"dependencies":{"react":"1","stripe":"1"}}"#)
        .unwrap();
    write_skill(&home.path().join(".claude/skills/pay"), "stripe-pay", "Takes money");
    let id = projects::add(&app, &folder, Kind::Project, None).unwrap();
    let mut skills: Vec<MarketSkill> =
        (0..5).map(|n| market("a/a", &format!("react-{n}"), 10 - n)).collect();
    skills.push(market("stripe/ai", "stripe", 1));
    let ideas = ideas_with(&app, &Pretend { skills, ..Pretend::default() }, &id).unwrap();
    assert_eq!(names(&ideas.found.skills), ["react-0", "react-1", "react-2", "stripe"]);
    assert_eq!(ideas.found.skills[3].matched, ["Stripe"]);
    assert_eq!(ideas.found.yours[0].name, "stripe-pay");
    assert_eq!(ideas.uses[0].file, "package.json");
    let error = ideas_with(&app, &Pretend::default(), "nope").unwrap_err();
    assert_eq!(error.code, Code::NotFound);
}

#[test]
fn one_word_alone_is_always_searched() {
    assert_eq!(super::words::important("Tools"), ["tools"]);
    assert!(super::words::important("help me").is_empty());
}

/// What skills.sh answered on a real computer, with "app" everywhere.
#[test]
fn a_common_word_does_not_decide_the_order() {
    let (_home, app) = app();
    let web = Pretend {
        skills: vec![
            market("someone/visual", "react-native-test-visually-app", 17),
            market("azure/skills", "app-onboard", 543_063),
            market("anthropics/skills", "webapp-testing", 246_948),
            market("vercel-labs/agent-skills", "vercel-react-best-practices", 1_027_952),
            market("a/pack", "react-testing", 9_000),
            market("a/pack", "react-testing", 8_000),
        ],
        ..Pretend::default()
    };
    let found = find_with(&app, &web, "test my react app").unwrap();
    let order = names(&found.skills);
    assert_eq!(order[0], "react-testing");
    assert_eq!(order.iter().filter(|name| **name == "react-testing").count(), 1);
    let at = |name: &str| order.iter().position(|one| *one == name).unwrap_or(usize::MAX);
    assert!(at("webapp-testing") < at("react-native-test-visually-app"), "{order:?}");
    assert!(at("react-native-test-visually-app") < at("app-onboard"), "{order:?}");
}
