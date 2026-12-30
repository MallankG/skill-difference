//! Starts a new skill from a small template.

use serde::Serialize;

use crate::app::App;
use crate::error::{Error, Result};
use crate::files;
use crate::library::{self, Confirm, Source, SourceKind, Target};

/// Agents refuse longer ones.
const MAX_NAME: usize = 64;
const MAX_DESCRIPTION: usize = 1024;

const BODY: &str = "
## When to use this

Say in one or two sentences what this skill is for.

## Steps

1. First, look at what is there.
2. Then do the work, one small step at a time.
3. At the end, check the result and say what changed.

## Rules

- Write down what must never happen, and why.

## Example

Show a good result here. One example helps more than many rules.
";

#[derive(Serialize)]
struct Header<'a> {
    name: &'a str,
    description: &'a str,
}

/// Puts a new skill in the library and adds it to the targets, if there are
/// any. Returns its name in the library.
pub fn create(app: &App, name: &str, description: &str, targets: &[Target]) -> Result<String> {
    let name = files::slug(name)
        .filter(|name| name.chars().count() <= MAX_NAME)
        .ok_or_else(|| Error::invalid("Give the skill a short name with letters or numbers."))?;
    let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
    if description.is_empty() {
        return Err(Error::invalid(
            "Say when an agent should use the skill. Agents choose skills by this sentence.",
        ));
    }
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(Error::invalid("The description can have at most 1024 letters."));
    }

    let temporary = tempfile::Builder::new()
        .prefix("new-skill-")
        .tempdir_in(&app.data)
        .map_err(|error| Error::io(&app.data, error))?;
    let folder = temporary.path().join(&name);
    let text = text(&name, &description)?;
    files::write_file(&folder.join("SKILL.md"), text.as_bytes())?;

    let source = Source {
        kind: SourceKind::Local,
        url: None,
        reference: None,
        subpath: None,
        revision: None,
    };
    let skill = library::install(app, &folder, Some(&name), source)?;
    if !targets.is_empty()
        && let Err(error) = library::deploy(app, std::slice::from_ref(&skill.slug), targets, None)
    {
        // All or nothing: the person should be able to try again.
        let _ = library::delete(app, &[library::library_id(&skill.slug)], Confirm::default());
        return Err(error);
    }
    Ok(skill.slug)
}

/// The YAML writer puts quotes where a description needs them.
fn text(name: &str, description: &str) -> Result<String> {
    let header = serde_yaml_ng::to_string(&Header { name, description })
        .map_err(|error| Error::invalid(format!("The description cannot be saved: {error}")))?;
    Ok(format!("---\n{header}---\n\n# {}\n{BODY}", title(name)))
}

/// `write-tests` becomes `Write tests`.
fn title(name: &str) -> String {
    let words = name.replace('-', " ");
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Code;
    use crate::metadata;
    use std::fs;

    #[test]
    fn writes_a_skill_that_agents_can_read() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        fs::create_dir_all(home.path().join(".claude")).unwrap();
        let target = Target { agent_id: "claude-code".into(), project_id: None };
        let slug =
            create(&app, "My Notes!", "Use when: \"notes\"\nare # needed", &[target]).unwrap();
        assert_eq!(slug, "my-notes");
        let text =
            fs::read_to_string(home.path().join(".claude/skills/my-notes/SKILL.md")).unwrap();
        let found = metadata::parse(&text);
        assert_eq!(found.name.as_deref(), Some("my-notes"));
        assert_eq!(found.description.as_deref(), Some("Use when: \"notes\" are # needed"));
        assert!(found.problems.is_empty() && text.contains("# My notes\n"));
    }

    #[test]
    fn a_failure_leaves_nothing_behind() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        assert_eq!(create(&app, "!!", "x", &[]).unwrap_err().code, Code::Invalid);
        assert_eq!(create(&app, "a", " \n", &[]).unwrap_err().code, Code::Invalid);
        assert_eq!(create(&app, "a", &"x".repeat(1025), &[]).unwrap_err().code, Code::Invalid);
        let nobody = Target { agent_id: "nobody".into(), project_id: None };
        assert!(create(&app, "a", "x", &[nobody]).is_err());
        assert!(library::list(&app).unwrap().is_empty());
        create(&app, "a", "x", &[]).unwrap();
        assert_eq!(create(&app, "a", "x", &[]).unwrap_err().code, Code::Conflict);
    }
}
