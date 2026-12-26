//! Turns the background service on and off with a pretend scheduler.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use skill_difference::app::App;
use skill_difference::error::{Code, Result};
use skill_difference::service::{System, set_with};
use tempfile::TempDir;

const PROGRAM: &str = "/opt/my apps/skill-difference";

/// Remembers the commands instead of running them.
#[derive(Default)]
struct Scheduler {
    commands: RefCell<Vec<String>>,
    /// Commands that start like this fail.
    failing: &'static str,
}

impl Scheduler {
    fn run(&self, program: &str, args: &[&str]) -> Result<bool> {
        let command = format!("{program} {}", args.join(" "));
        let fails = !self.failing.is_empty() && command.starts_with(self.failing);
        self.commands.borrow_mut().push(command);
        Ok(!fails)
    }

    fn ran(&self, start: &str) -> bool {
        self.commands.borrow().iter().any(|command| command.starts_with(start))
    }
}

fn app() -> (TempDir, App) {
    let home = TempDir::new().unwrap();
    let app = App::open(home.path()).unwrap();
    (home, app)
}

fn set(app: &App, on: bool, system: System, scheduler: &Scheduler) -> Result<bool> {
    let run = |program: &str, args: &[&str]| scheduler.run(program, args);
    set_with(app, on, system, Path::new(PROGRAM), &run).map(|status| status.on)
}

fn timer(app: &App) -> PathBuf {
    app.home.join(".config/systemd/user/skill-difference.timer")
}

#[test]
fn linux_gets_a_timer_that_can_be_removed() {
    let (_home, app) = app();
    let scheduler = Scheduler::default();
    assert!(set(&app, true, System::Linux, &scheduler).unwrap());
    assert!(set(&app, true, System::Linux, &scheduler).unwrap(), "twice is fine");
    let service = fs::read_to_string(timer(&app).with_extension("service")).unwrap();
    assert!(service.contains(&format!("ExecStart=\"{PROGRAM}\" background")));
    assert!(scheduler.ran("systemctl --user enable --now skill-difference.timer"));

    let other = timer(&app).with_file_name("other.timer");
    fs::write(&other, "x").unwrap();
    assert!(!set(&app, false, System::Linux, &scheduler).unwrap());
    assert!(scheduler.ran("systemctl --user disable --now skill-difference.timer"));
    assert!(!timer(&app).exists() && other.exists());
}

#[cfg(unix)]
#[test]
fn macos_gets_a_launch_agent() {
    let (_home, app) = app();
    let scheduler = Scheduler::default();
    assert!(set(&app, true, System::Mac, &scheduler).unwrap());
    let file = app.home.join("Library/LaunchAgents/skill-difference.background.plist");
    assert!(fs::read_to_string(&file).unwrap().contains(PROGRAM));
    assert!(scheduler.ran("launchctl bootstrap gui/"));
    assert!(!set(&app, false, System::Mac, &scheduler).unwrap());
    assert!(scheduler.ran("launchctl bootout gui/"));
    assert!(!file.exists());
}

#[test]
fn windows_gets_a_task() {
    let (_home, app) = app();
    let scheduler = Scheduler::default();
    assert!(set(&app, true, System::Windows, &scheduler).unwrap());
    assert!(scheduler.ran("schtasks /Create /TN Skill Difference background /XML"));
    assert!(!app.data.join("background-task.xml").exists());
    set(&app, false, System::Windows, &scheduler).unwrap();
    assert!(scheduler.ran("schtasks /Delete /TN Skill Difference background /F"));
}

#[test]
fn a_file_from_somebody_else_is_never_touched() {
    let (_home, app) = app();
    fs::create_dir_all(timer(&app).parent().unwrap()).unwrap();
    fs::write(timer(&app), "[Timer]\n").unwrap();
    for on in [true, false] {
        let scheduler = Scheduler::default();
        let error = set(&app, on, System::Linux, &scheduler).unwrap_err();
        assert_eq!(error.code, Code::Conflict);
        assert!(scheduler.commands.borrow().is_empty());
    }
    assert_eq!(fs::read_to_string(timer(&app)).unwrap(), "[Timer]\n");
}

#[test]
fn a_refused_job_leaves_nothing_behind() {
    let (_home, app) = app();
    let scheduler = Scheduler { failing: "systemctl --user enable", ..Scheduler::default() };
    let error = set(&app, true, System::Linux, &scheduler).unwrap_err();
    assert_eq!(error.code, Code::Unsupported);
    assert!(!timer(&app).exists() && !timer(&app).with_extension("service").exists());
}
