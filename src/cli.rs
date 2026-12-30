//! The command line. Most commands call the same `api::call` as the page, so
//! `--json` prints exactly what `docs/ARCHITECTURE.md` describes.

mod background;
mod find;
mod get;
mod manage;
mod serve;
mod show;
mod skills;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use serde_json::{Value, json};
use skill_difference::api;
use skill_difference::app::App;
use skill_difference::error::{Error, Need, Result};

/// See, clean up and share the skills of every AI coding tool on this computer.
///
/// Without a command, this opens the page in your browser. Skills can be named
/// by id, short name or name.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Print JSON for scripts. Errors are JSON on stderr
    #[arg(long, global = true)]
    json: bool,
    /// Use this folder instead of your home folder
    #[arg(long, global = true, value_name = "FOLDER")]
    home: Option<PathBuf>,
    /// Do not open the browser
    #[arg(long)]
    no_open: bool,
    /// Use this port instead of a free one
    #[arg(long, default_value_t = 0, hide_default_value = true)]
    port: u16,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// List skills
    #[command(alias = "scan")]
    List(skills::ListArgs),
    /// Show one skill with its files and text
    Show(skills::ShowArgs),
    /// Find skills for something you need, in your own words
    Find(get::FindArgs),
    /// What is popular on skills.sh now, for everything or for one use
    Trending {
        /// Such as design, development or marketing
        #[arg(value_parser = manage::use_cases())]
        use_case: Option<String>,
    },
    /// Start a new skill from a template
    New(skills::NewArgs),
    /// Install skills from a folder, archive, Git address or owner/repo
    Install(get::InstallArgs),
    /// Add skills to agents
    Add(skills::AddArgs),
    /// Take skills out of agents
    Remove(skills::RemoveArgs),
    /// Move skills to the trash, everywhere
    Delete(skills::DeleteArgs),
    /// Bring back what was last deleted or removed, or one thing by its id
    Undo { id: Option<String> },
    /// Switch a skill on
    On { skill: String },
    /// Switch a skill off without deleting it
    Off(skills::OffArgs),
    /// Move skills into the library
    Adopt {
        #[arg(required = true)]
        skills: Vec<String>,
    },
    /// Look for updates, and install them with --apply
    Update(get::UpdateArgs),
    /// Count how often skills were used
    Usage(manage::UsageArgs),
    /// Say whether the logs of your agents may be read to count uses
    Logs { action: Option<manage::LogsAction> },
    /// List skills that nobody used lately
    Unused {
        #[arg(long, default_value_t = 90)]
        days: u32,
    },
    /// List skills that you have more than once
    Duplicates,
    /// Look for risky things in the folder of a skill
    Check { folder: PathBuf },
    /// List agents, or switch them on and off
    Agents {
        #[command(subcommand)]
        action: Option<manage::AgentAction>,
    },
    /// Groups of skills
    Presets {
        #[command(subcommand)]
        action: Option<manage::PresetAction>,
    },
    /// Project folders and their skills
    Projects {
        #[command(subcommand)]
        action: Option<manage::ProjectAction>,
    },
    /// Where skills are stored, and folders to look in
    Folders {
        #[command(subcommand)]
        action: Option<manage::FolderAction>,
    },
    /// Tags of skills
    Tags {
        #[command(subcommand)]
        action: Option<manage::TagAction>,
    },
    /// MCP servers of agents
    Mcp {
        #[command(subcommand)]
        action: Option<manage::McpAction>,
    },
    /// Backup to a Git repository
    Backup {
        #[command(subcommand)]
        action: Option<manage::BackupAction>,
    },
    /// What was deleted
    Trash {
        #[command(subcommand)]
        action: Option<manage::TrashAction>,
    },
    /// What was done lately. Save it with: activity --json > activity.json
    Activity {
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// List everything that needs your attention
    Doctor,
    /// Remove every link that leads nowhere
    CleanLinks {
        /// Only list them
        #[arg(long)]
        dry_run: bool,
    },
    /// Copy a skill to a folder
    Export { skill: String, folder: PathBuf },
    /// The skill that teaches AI agents to use this command
    AgentSkill {
        #[command(subcommand)]
        action: manage::AgentSkillAction,
    },
    /// Do what is due now: count use, update, back up. For the background job
    Background,
    /// The background job of this computer
    Service { action: manage::ServiceAction },
}

/// Which agents, and optionally in which project.
#[derive(Args)]
struct Where {
    /// An agent, by id or name. Repeat it for more agents
    #[arg(long = "agent", short = 'a', value_name = "AGENT")]
    agents: Vec<String>,
    /// Only in this project, by id, name or path
    #[arg(long)]
    project: Option<String>,
}

/// How to add a skill. Without a flag, your setting decides.
#[derive(Args)]
struct How {
    /// Link to the library
    #[arg(long, conflicts_with = "copy")]
    link: bool,
    /// Make a copy
    #[arg(long)]
    copy: bool,
}

impl How {
    fn mode(&self) -> Option<&'static str> {
        match (self.link, self.copy) {
            (true, _) => Some("link"),
            (_, true) => Some("copy"),
            _ => None,
        }
    }
}

/// Things the person can agree to in advance.
#[derive(Args)]
struct Agree {
    /// Go on although other agents are affected too
    #[arg(long)]
    shared: bool,
    /// Go on although files you changed are affected
    #[arg(long)]
    edited: bool,
}

impl Agree {
    fn confirm(&self) -> Value {
        json!({ "shared": self.shared, "edited": self.edited })
    }
}

/// What every command needs.
struct Session {
    app: App,
    json: bool,
}

impl Session {
    fn call(&self, name: &str, body: Value) -> Result<Value> {
        api::call(&self.app, name, body)
    }

    /// Prints the answer for scripts, or `text` for people.
    fn print(&self, answer: &Value, text: String) {
        let text = if self.json { format!("{answer:#}") } else { plain(&text) };
        // `println!` would stop the program when `| head` closes the pipe.
        let _ = writeln!(std::io::stdout(), "{}", text.trim_end());
    }
}

/// Names and texts come from strangers. Without this they could move the
/// cursor or change colours in the terminal.
fn plain(text: &str) -> String {
    let is_odd = |c: char| c.is_control() && c != '\n' && c != '\t';
    text.chars().map(|c| if is_odd(c) { '\u{fffd}' } else { c }).collect()
}

pub fn start() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            print_error(&error, json);
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let home = cli
        .home
        .or_else(std::env::home_dir)
        .ok_or_else(|| Error::not_found("Could not find your home folder. Pass it with --home."))?;
    if !home.is_dir() {
        return Err(Error::not_found(format!("{} is not a folder.", home.display())));
    }
    let app = App::open(&home)?;
    let Some(command) = cli.command else {
        return serve::serve(app, cli.port, !cli.no_open, cli.json);
    };
    let session = &Session { app, json: cli.json };
    match command {
        Command::List(args) => skills::list(session, &args),
        Command::Show(args) => skills::show(session, &args),
        Command::Find(args) => get::find(session, &args),
        Command::Trending { use_case } => manage::trending(session, use_case),
        Command::New(args) => skills::new(session, &args),
        Command::Install(args) => get::install(session, &args),
        Command::Add(args) => skills::add(session, &args),
        Command::Remove(args) => skills::remove(session, &args),
        Command::Delete(args) => skills::delete(session, &args),
        Command::Undo { id } => skills::undo(session, id),
        Command::On { skill } => skills::on(session, &skill),
        Command::Off(args) => skills::off(session, &args),
        Command::Adopt { skills } => skills::adopt(session, &skills),
        Command::Update(args) => get::update(session, &args),
        Command::Usage(args) => manage::usage(session, &args),
        Command::Logs { action } => manage::logs(session, action),
        Command::Unused { days } => manage::unused(session, days),
        Command::Duplicates => manage::duplicates(session),
        Command::Check { folder } => get::check(session, &folder),
        Command::Agents { action } => manage::agents(session, action),
        Command::Presets { action } => manage::presets(session, action),
        Command::Projects { action } => manage::projects(session, action),
        Command::Folders { action } => manage::folders(session, action),
        Command::Tags { action } => manage::tags(session, action),
        Command::Mcp { action } => manage::mcp(session, action),
        Command::Backup { action } => manage::backup(session, action),
        Command::Trash { action } => manage::trash(session, action),
        Command::Activity { limit } => manage::activity(session, limit),
        Command::Doctor => manage::doctor(session),
        Command::CleanLinks { dry_run } => manage::clean_links(session, dry_run),
        Command::Export { skill, folder } => skills::export(session, &skill, &folder),
        Command::AgentSkill { action } => manage::agent_skill(session, action),
        Command::Background => background::run(session),
        Command::Service { action } => manage::service(session, action),
    }
}

fn print_error(error: &Error, json: bool) {
    let text = if json {
        format!("{:#}", json!({ "error": error }))
    } else {
        let mut text = format!("Error: {}", error.message);
        for detail in &error.details {
            text.push_str(&format!("\n  {detail}"));
        }
        if !error.needs.is_empty() {
            let flags: Vec<&str> = error.needs.iter().map(|need| flag(*need)).collect();
            text.push_str(&format!("\nTo go on, add {}.", flags.join(" ")));
        }
        plain(&text)
    };
    let _ = writeln!(std::io::stderr(), "{text}");
}

fn flag(need: Need) -> &'static str {
    match need {
        Need::Shared => "--shared",
        Need::Edited => "--edited",
        Need::Danger => "--danger",
        Need::Public => "--public",
    }
}
