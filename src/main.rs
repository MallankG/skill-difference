use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use skill_difference::agents::{self, Agent};
use skill_difference::metadata::Problem;
use skill_difference::scan::{self, Report};

/// Find the skills every AI coding tool on this computer can use.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Print JSON for scripts
    #[arg(long, global = true)]
    json: bool,
    /// Look in this folder instead of your home folder
    #[arg(long, global = true, value_name = "FOLDER")]
    home: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List every skill. Reads files only and changes nothing
    Scan,
    /// List the supported agents and show which are installed
    Agents,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("Error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let home = cli
        .home
        .or_else(std::env::home_dir)
        .ok_or("Could not find your home folder. Pass it with --home.")?;
    if !home.is_dir() {
        return Err(format!("{} is not a folder.", home.display()));
    }

    let agents = agents::built_in();
    match cli.command {
        Command::Scan => {
            let report = scan::scan(&home, &agents);
            if cli.json {
                print_json(&report)?;
            } else {
                print_report(&report);
            }
        }
        Command::Agents if cli.json => {
            let rows: Vec<_> = agents
                .iter()
                .map(|agent| {
                    serde_json::json!({ "agent": agent, "installed": agent.is_installed(&home) })
                })
                .collect();
            print_json(&rows)?;
        }
        Command::Agents => print_agents(&agents, &home),
    }
    Ok(())
}

fn print_json(value: &impl serde::Serialize) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    println!("{text}");
    Ok(())
}

fn print_agents(agents: &[Agent], home: &std::path::Path) {
    for agent in agents {
        let mark = if agent.is_installed(home) { "installed" } else { "-" };
        println!("{:<20} {:<10} ~/{}", agent.name, mark, agent.skills_dir);
    }
}

fn print_report(report: &Report) {
    for skill in &report.skills {
        let agents = if skill.agents.is_empty() {
            "no installed agent".to_string()
        } else {
            skill.agents.join(", ")
        };
        println!("{}  [{agents}]", skill.name);
        println!("    {}", skill.path.display());
        for problem in &skill.problems {
            println!("    ! {}", describe(problem));
        }
    }
    for folder in &report.unreadable_folders {
        println!("! Could not read {}: {}", folder.path.display(), folder.reason);
    }

    let with_problems = report.skills.iter().filter(|skill| !skill.problems.is_empty()).count();
    println!(
        "\n{} skills, {} installed agents, {with_problems} skills with problems",
        report.skills.len(),
        report.installed_agents.len(),
    );
}

fn describe(problem: &Problem) -> String {
    match problem {
        Problem::BrokenLink => "The link points to a folder that no longer exists".into(),
        Problem::Unreadable(reason) => format!("Could not read SKILL.md: {reason}"),
        Problem::MissingHeader => "SKILL.md has no header".into(),
        Problem::InvalidHeader(reason) => format!("The header has a mistake: {reason}"),
        Problem::MissingName => "The header has no name".into(),
        Problem::MissingDescription => "The header has no description".into(),
    }
}
