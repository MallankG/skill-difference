//! The optional background service.
//!
//! It is one small job of the system's own scheduler that runs
//! `skill-difference background` every hour, only for this user. The job asks
//! `due` what there is to do. Nothing of ours stays running in between.

mod files;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

use crate::app::{App, now};
use crate::backup;
use crate::error::{Code, Error, Result};
use crate::files::{occupied, write_file};
use files::{MARKER, launch_agent, systemd_service, systemd_timer, utf16, windows_task};

const MAC_LABEL: &str = "skill-difference.background";
const LINUX_NAME: &str = "skill-difference";
const WINDOWS_TASK: &str = "Skill Difference background";
/// When skills were last checked for updates.
const LAST_CHECK: &str = "last_update_check";
const DEFAULT_HOURS: i64 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Status {
    pub supported: bool,
    pub on: bool,
}

/// What the background job should do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Due {
    pub check_updates: bool,
    /// Also install the updates that the check finds.
    pub apply_updates: bool,
    pub backup: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    Mac,
    Linux,
    Windows,
}

impl System {
    fn current() -> Option<Self> {
        if cfg!(target_os = "macos") {
            Some(Self::Mac)
        } else if cfg!(windows) {
            Some(Self::Windows)
        } else if cfg!(target_os = "linux") && Path::new("/run/systemd/system").is_dir() {
            // This folder exists only when systemd manages the computer.
            Some(Self::Linux)
        } else {
            None
        }
    }
}

/// Runs a system command and says whether it worked. Tests pass their own, so
/// they never touch the real scheduler.
pub type Run<'a> = &'a dyn Fn(&str, &[&str]) -> Result<bool>;

fn run_command(program: &str, args: &[&str]) -> Result<bool> {
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| Error::new(Code::Unsupported, format!("{program}: {error}")))?;
    Ok(status.success())
}

pub fn status(app: &App) -> Result<Status> {
    match System::current() {
        Some(system) => Ok(Status { supported: true, on: is_on(app, system, &run_command)? }),
        None => Ok(Status { supported: false, on: false }),
    }
}

/// Turns the hourly job on or off.
pub fn set(app: &App, on: bool) -> Result<Status> {
    let system = System::current().ok_or_else(|| {
        Error::new(Code::Unsupported, "This system has no scheduler that we can use.")
    })?;
    let program = std::env::current_exe()
        .map_err(|error| Error::new(Code::Io, format!("Could not find this program: {error}")))?;
    set_with(app, on, system, &program, &run_command)
}

/// `set` with everything that belongs to the real computer passed in.
#[doc(hidden)]
pub fn set_with(app: &App, on: bool, system: System, program: &Path, run: Run) -> Result<Status> {
    let _lock = app.write_lock()?;
    let files = our_files(app, system);
    // Check first: never replace or remove a file that somebody else made.
    if let Some(file) = files.iter().find(|file| occupied(file) && !is_ours(file)) {
        return Err(Error::conflict("Another program's file is in the way.")
            .with_details([file.display().to_string()]));
    }
    if on {
        turn_on(app, system, program, run)?;
    } else {
        turn_off(app, system, &files, run)?;
    }
    app.record(if on { "service.on" } else { "service.off" }, "")?;
    Ok(Status { supported: true, on: is_on(app, system, run)? })
}

fn turn_on(app: &App, system: System, program: &Path, run: Run) -> Result<()> {
    let program = program
        .to_str()
        .filter(|program| !program.chars().any(char::is_control))
        .ok_or_else(|| Error::invalid("This program is in a folder with an unusual name."))?;
    let files = our_files(app, system);
    // A program that moved leaves an old job behind. Stop that one first.
    turn_off(app, system, &files, run)?;
    let started =
        write_files(&files, system, program).and_then(|()| start(app, system, &files, run));
    if let Err(error) = started {
        // Leave nothing half done. The first error is the one that matters.
        let _ = turn_off(app, system, &files, run);
        return Err(error);
    }
    if system == System::Windows {
        // Windows keeps its own copy of the task.
        remove_files(&files)?;
    }
    Ok(())
}

fn write_files(files: &[PathBuf], system: System, program: &str) -> Result<()> {
    let contents = match system {
        System::Mac => vec![launch_agent(MAC_LABEL, program).into_bytes()],
        System::Linux => vec![systemd_service(program).into_bytes(), systemd_timer().into_bytes()],
        System::Windows => vec![utf16(&windows_task(program))],
    };
    files.iter().zip(contents).try_for_each(|(file, content)| write_file(file, &content))
}

fn start(app: &App, system: System, files: &[PathBuf], run: Run) -> Result<()> {
    let file = files[0].to_string_lossy();
    let worked = match system {
        System::Mac => run("launchctl", &["bootstrap", &mac_domain(app)?, &file])?,
        System::Linux => {
            let timer = format!("{LINUX_NAME}.timer");
            run("systemctl", &["--user", "daemon-reload"])?
                && run("systemctl", &["--user", "enable", "--now", &timer])?
        }
        System::Windows => run("schtasks", &["/Create", "/TN", WINDOWS_TASK, "/XML", &file, "/F"])?,
    };
    if worked {
        return Ok(());
    }
    Err(Error::new(Code::Unsupported, "The system did not accept the background job."))
}

/// Stops the job and removes only our own files. Works when it is already off.
fn turn_off(app: &App, system: System, files: &[PathBuf], run: Run) -> Result<()> {
    if system == System::Windows {
        if is_registered(run)? && !run("schtasks", &["/Delete", "/TN", WINDOWS_TASK, "/F"])? {
            return Err(Error::new(Code::Io, "Windows did not remove the background job."));
        }
        return remove_files(files);
    }
    if !files.iter().any(|file| occupied(file)) {
        return Ok(());
    }
    // These also fail when the job was not running, which is fine.
    if system == System::Mac {
        run("launchctl", &["bootout", &format!("{}/{MAC_LABEL}", mac_domain(app)?)])?;
        return remove_files(files);
    }
    run("systemctl", &["--user", "disable", "--now", &format!("{LINUX_NAME}.timer")])?;
    remove_files(files)?;
    run("systemctl", &["--user", "daemon-reload"])?;
    Ok(())
}

fn remove_files(files: &[PathBuf]) -> Result<()> {
    for file in files.iter().filter(|file| is_ours(file)) {
        fs::remove_file(file).map_err(|error| Error::io(file, error))?;
    }
    Ok(())
}

fn is_on(app: &App, system: System, run: Run) -> Result<bool> {
    match system {
        System::Windows => is_registered(run),
        _ => Ok(our_files(app, system).iter().all(|file| is_ours(file))),
    }
}

fn is_registered(run: Run) -> Result<bool> {
    run("schtasks", &["/Query", "/TN", WINDOWS_TASK])
}

fn our_files(app: &App, system: System) -> Vec<PathBuf> {
    match system {
        System::Mac => vec![app.home.join(format!("Library/LaunchAgents/{MAC_LABEL}.plist"))],
        System::Linux => ["service", "timer"]
            .map(|kind| app.home.join(format!(".config/systemd/user/{LINUX_NAME}.{kind}")))
            .to_vec(),
        System::Windows => vec![app.data.join("background-task.xml")],
    }
}

fn is_ours(file: &Path) -> bool {
    let Ok(bytes) = fs::read(file) else { return false };
    // The Windows file is UTF-16. Without its zero bytes the marker is readable.
    let plain: Vec<u8> = bytes.into_iter().filter(|byte| *byte != 0).collect();
    String::from_utf8_lossy(&plain).contains(MARKER)
}

/// launchd names a signed-in user by number, such as `gui/501`.
fn mac_domain(app: &App) -> Result<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // The person's data folder belongs to them, which gives us the number.
        let data = fs::metadata(&app.data).map_err(|error| Error::io(&app.data, error))?;
        Ok(format!("gui/{}", data.uid()))
    }
    #[cfg(not(unix))]
    {
        let _ = app;
        Err(Error::new(Code::Unsupported, "This works only on macOS."))
    }
}

/// What the background job should do now. The job runs hourly, and this decides
/// whether it is time, so changing the setting never touches the scheduler.
pub fn due(app: &App) -> Result<Due> {
    due_at(app, OffsetDateTime::now_utc())
}

/// Call this after checking for updates.
pub fn mark_checked(app: &App) -> Result<()> {
    app.set_setting(LAST_CHECK, Some(&now()))
}

fn due_at(app: &App, time: OffsetDateTime) -> Result<Due> {
    let hours = app.setting("check_every_hours")?;
    let hours = hours.and_then(|hours| hours.parse().ok()).unwrap_or(DEFAULT_HOURS);
    let is_true = |key: &str| Ok::<_, Error>(app.setting(key)?.as_deref() == Some("true"));

    // 0 hours means "never check for updates". Backups have their own switch.
    let check_updates = hours > 0 && is_time(app.setting(LAST_CHECK)?, hours, time);
    let backup_hours = if hours > 0 { hours } else { DEFAULT_HOURS };
    let backup = is_true("auto_backup")?
        && backup::is_connected(app)?
        && is_time(app.setting(backup::LAST_AT)?, backup_hours, time);
    Ok(Due { check_updates, apply_updates: check_updates && is_true("auto_update")?, backup })
}

fn is_time(last: Option<String>, hours: i64, now: OffsetDateTime) -> bool {
    let last = last.and_then(|last| OffsetDateTime::parse(&last, &Rfc3339).ok());
    let Some(last) = last else { return true };
    // The job never starts at exactly the same second, so allow five minutes.
    // A time in the future means that the clock was changed.
    let wait = Duration::hours(hours.min(24 * 365)) - Duration::minutes(5);
    last > now || now - last >= wait
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> (tempfile::TempDir, App) {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        (home, app)
    }

    #[test]
    fn work_is_due_after_the_chosen_hours() {
        let (_home, app) = app();
        let start = OffsetDateTime::now_utc();
        let check = |hours| due_at(&app, start + Duration::hours(hours)).unwrap().check_updates;
        assert!(check(0));
        mark_checked(&app).unwrap();
        assert!(!check(0) && !check(23) && check(24));
        app.set_setting("check_every_hours", Some("1")).unwrap();
        assert!(!check(0) && check(1));
        app.set_setting("check_every_hours", Some("0")).unwrap();
        assert!(!check(1000));
        app.set_setting("check_every_hours", Some("24")).unwrap();
        assert!(check(-5), "a clock that was set back must not stop the checks");
    }

    #[test]
    fn updates_and_backups_follow_their_switches() {
        let (_home, app) = app();
        let nothing_extra = Due { check_updates: true, apply_updates: false, backup: false };
        assert_eq!(due(&app).unwrap(), nothing_extra);
        app.set_setting("auto_update", Some("true")).unwrap();
        app.set_setting("auto_backup", Some("true")).unwrap();
        assert!(due(&app).unwrap().apply_updates);
        assert!(!due(&app).unwrap().backup, "no repository is connected");
        app.set_setting("backup_url", Some("https://a.b/c")).unwrap();
        assert!(due(&app).unwrap().backup);
        app.set_setting(backup::LAST_AT, Some(&now())).unwrap();
        assert!(!due(&app).unwrap().backup);
    }
}
