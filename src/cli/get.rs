//! Commands that bring in skills and keep them new.

use std::path::Path;

use clap::Args;
use serde_json::{Value, json};
use skill_difference::error::{Code, Error, Need, Result};
use skill_difference::{safety, secrets};

use super::find::{self, ids, items};
use super::show::{finding, joined, lines, or_none, text};
use super::{How, Session, Where};

#[derive(Args)]
pub struct FindArgs {
    /// What you need, such as: test my React app
    #[arg(required = true)]
    need: Vec<String>,
}

pub fn find(session: &Session, args: &FindArgs) -> Result<()> {
    let answer = session.call("market.find", json!({ "need": args.need.join(" ") }))?;
    session.print(&answer, found_skills(&answer));
    Ok(())
}

/// The skills that are here first, because they cost nothing to try.
pub fn found_skills(found: &Value) -> String {
    let mut parts = Vec::new();
    let yours = lines(&found["yours"], |skill| {
        let state = if skill["is_off"] == true {
            "switched off".to_string()
        } else {
            or_none(joined(&skill["agents"]), "no agent")
        };
        format!("  {}  [{state}]  {}", text(&skill["name"]), text(&skill["id"]))
    });
    if !yours.is_empty() {
        parts.push(format!("On this computer already:\n{yours}"));
    }
    let skills = lines(&found["skills"], found_skill);
    if !skills.is_empty() {
        parts.push(format!("On skills.sh:\n{skills}"));
        parts.push("Look first: skill-difference install OWNER/REPO@NAME --dry-run".to_string());
    }
    match found["error"].as_str() {
        Some(error) => parts.push(format!("! {error}")),
        None if skills.is_empty() => parts.push(
            "Nothing on skills.sh fits. Try other words, or start your own: skill-difference new"
                .to_string(),
        ),
        None => {}
    }
    parts.join("\n\n")
}

fn found_skill(skill: &Value) -> String {
    let mut facts = vec![format!("{} installs", text(&skill["installs"]))];
    if skill["is_known"] == true {
        facts.push("well-known publisher".to_string());
    }
    if let Some(stars) = skill["repo"]["stars"].as_u64() {
        facts.push(format!("{stars} stars"));
    }
    if skill["repo"]["archived"] == true {
        facts.push("no longer maintained".to_string());
    }
    if skill["installed_id"].is_string() {
        facts.push("installed".to_string());
    }
    format!("  {}  ({})\n    {}", text(&skill["from"]), facts.join(", "), text(&skill["page"]))
}

#[derive(Args)]
pub struct InstallArgs {
    /// A folder, an archive, a Git address, or owner/repo
    from: String,
    /// Which skill, when there are several. Repeat it for more
    #[arg(long, short, value_name = "NAME", conflicts_with = "all")]
    skill: Vec<String>,
    /// Install every skill found
    #[arg(long)]
    all: bool,
    #[command(flatten)]
    place: Where,
    #[command(flatten)]
    how: How,
    /// Install although the safety check found something dangerous
    #[arg(long)]
    danger: bool,
    /// Only say what would be installed
    #[arg(long)]
    dry_run: bool,
}

pub fn install(session: &Session, args: &InstallArgs) -> Result<()> {
    // Without agents, the skills only go into the library.
    let targets = if args.place.agents.is_empty() {
        Vec::new()
    } else {
        find::targets(session, &args.place)?
    };
    let preview = session.call("install.preview", json!({ "from": full_path(&args.from)? }))?;
    let result = install_preview(session, args, &preview, targets);
    if result.is_err() || args.dry_run {
        // The first error is the useful one.
        let _ = session.call("install.cancel", json!({ "preview_id": preview["preview_id"] }));
    }
    result
}

/// The library knows nothing about the folder the person is in.
fn full_path(from: &str) -> Result<String> {
    if !from.starts_with('.') && !Path::new(from).is_file() {
        return Ok(from.to_string());
    }
    let path = std::path::absolute(from).map_err(|error| Error::io(Path::new(from), error))?;
    Ok(path.to_string_lossy().into_owned())
}

fn install_preview(
    session: &Session,
    args: &InstallArgs,
    preview: &Value,
    targets: Vec<Value>,
) -> Result<()> {
    let skills = choose(args, preview["skills"].as_array().cloned().unwrap_or_default())?;
    if args.dry_run {
        let answer = json!({ "dry_run": true, "skills": skills, "targets": targets });
        let text = lines(&answer["skills"], |skill| {
            let findings = lines(&skill["findings"], |found| format!("    {}", finding(found)));
            format!("Would install {}\n{findings}", text(&skill["name"])).trim_end().to_string()
        });
        session.print(&answer, text);
        return Ok(());
    }
    refuse_danger(&skills, args.danger)?;

    let choices: Vec<Value> =
        skills.iter().map(|skill| json!({ "subpath": skill["subpath"] })).collect();
    let body = json!({
        "preview_id": preview["preview_id"],
        "choices": choices,
        "targets": targets,
        "mode": args.how.mode(),
    });
    let answer = session.call("install.confirm", body)?;
    let mut text = lines(&answer["slugs"], |slug| format!("Installed {}", text(slug)));
    if args.place.agents.is_empty() {
        text.push_str("\nNo agent uses it yet. Add it with: skill-difference add");
    }
    session.print(&answer, text);
    Ok(())
}

fn choose(args: &InstallArgs, found: Vec<Value>) -> Result<Vec<Value>> {
    if !args.skill.is_empty() {
        let pick = |name: &String| {
            find::pick(&found, name, &["name", "slug", "subpath"], "skill in there").cloned()
        };
        return args.skill.iter().map(pick).collect();
    }
    if found.len() > 1 && !args.all {
        let names = found.iter().map(|skill| text(&skill["name"]));
        let message = "There are several skills. Choose with --skill NAME, or use --all.";
        return Err(Error::invalid(message).with_details(names));
    }
    Ok(found)
}

fn refuse_danger(skills: &[Value], agreed: bool) -> Result<()> {
    let is_danger = |found: &&Value| found["level"] == "danger";
    let dangers: Vec<String> = skills
        .iter()
        .flat_map(|skill| skill["findings"].as_array().into_iter().flatten())
        .filter(is_danger)
        .map(finding)
        .collect();
    if agreed || dangers.is_empty() {
        return Ok(());
    }
    let message = "The safety check found something dangerous. Nothing was installed.";
    Err(Error::needs_confirmation(message, &[Need::Danger]).with_details(dangers))
}

#[derive(Args)]
pub struct UpdateArgs {
    /// Without names: every skill in the library
    skills: Vec<String>,
    /// Install the updates
    #[arg(long)]
    apply: bool,
    /// Replace files that you changed. The old ones become a version
    #[arg(long)]
    edited: bool,
    /// Update although the new version has new risks
    #[arg(long)]
    danger: bool,
    /// Show what the updates would change
    #[arg(long, conflicts_with = "apply")]
    dry_run: bool,
}

pub fn update(session: &Session, args: &UpdateArgs) -> Result<()> {
    let chosen = find::skills(session, &args.skills)?;
    let body = if chosen.is_empty() { json!({}) } else { json!({ "ids": ids(&chosen) }) };
    let checked = session.call("updates.check", body)?;
    let available: Vec<String> = checked
        .as_array()
        .into_iter()
        .flatten()
        .filter(|one| one["status"] == "available")
        .map(|one| format!("lib:{}", text(&one["slug"])))
        .collect();
    if args.dry_run {
        return show_changes(session, &available);
    }
    if !args.apply || available.is_empty() {
        let text = or_none(lines(&checked, status_line), "The library is empty.");
        session.print(&checked, text);
        return Ok(());
    }
    let confirm = json!({ "edited": args.edited, "danger": args.danger });
    let applied = session.call("updates.apply", json!({ "ids": available, "confirm": confirm }))?;
    session.print(&applied, lines(&applied, status_line));
    refuse_unfinished(&applied)
}

fn status_line(one: &Value) -> String {
    let line = format!("{}: {}", text(&one["slug"]), text(&one["status"]).replace('_', " "));
    match one["detail"].as_str() {
        Some(detail) => format!("{line}. {detail}"),
        None => line,
    }
}

/// Some skills can be updated while others are not. That is still an error for
/// a script.
pub fn refuse_unfinished(applied: &Value) -> Result<()> {
    let left: Vec<&Value> = applied
        .as_array()
        .into_iter()
        .flatten()
        .filter(|one| one["status"] == "error" || one["status"] == "needs_confirmation")
        .collect();
    if left.is_empty() {
        return Ok(());
    }
    let mut needs = Vec::new();
    for (name, need) in [("edited", Need::Edited), ("danger", Need::Danger)] {
        let is_needed = |one: &&Value| {
            one["needs"].as_array().is_some_and(|needs| needs.iter().any(|need| need == name))
        };
        if left.iter().any(is_needed) {
            needs.push(need);
        }
    }
    let code = if needs.is_empty() { Code::Invalid } else { Code::NeedsConfirmation };
    let slugs = left.iter().map(|one| text(&one["slug"]));
    let mut error = Error::new(code, "These skills were not updated:").with_details(slugs);
    error.needs = needs;
    Err(error)
}

fn show_changes(session: &Session, available: &[String]) -> Result<()> {
    let mut skills = Vec::new();
    for id in available {
        let mut preview = session.call("updates.preview", json!({ "id": id }))?;
        preview["id"] = json!(id);
        skills.push(preview);
    }
    let answer = json!({ "dry_run": true, "skills": skills });
    let text = lines(&answer["skills"], |skill| {
        let mut parts = vec![text(&skill["id"])];
        for change in items(skill["changes"].clone()) {
            parts.push(format!("  {} {}", text(&change["kind"]), text(&change["path"])));
            parts.push(text(&change["diff"]));
        }
        for path in items(skill["loses"].clone()) {
            parts.push(format!("  You changed {}. This needs --edited.", text(&path)));
        }
        parts.extend(items(skill["findings"].clone()).iter().map(finding));
        parts.retain(|part| !part.is_empty());
        parts.join("\n")
    });
    session.print(&answer, or_none(text, "Everything is up to date."));
    Ok(())
}

pub fn check(session: &Session, folder: &Path) -> Result<()> {
    if !folder.is_dir() {
        return Err(Error::not_found(format!("{} is not a folder.", folder.display())));
    }
    let findings = json!([safety::brief(safety::check(folder)), secrets::check(folder)].concat());
    let text = or_none(lines(&findings, finding), "Found nothing risky. Still read it yourself.");
    session.print(&findings, text);
    Ok(())
}
