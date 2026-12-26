//! Opens folders and web pages with the programs of this computer.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::{Code, Error, Result};

/// Shows a folder in the file manager.
pub fn open_folder(folder: &Path) -> Result<()> {
    if !folder.is_dir() {
        return Err(Error::not_found(format!("{} is not there.", folder.display())));
    }
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut command = Command::new(program);
    command.arg(folder);
    start(command)
}

/// Opens an address in the person's browser.
pub fn open_address(address: &str) -> Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        // `start` is part of the shell, and the shell gives `&` a meaning.
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new("xdg-open")
    };
    command.arg(address);
    start(command)
}

fn start(mut command: Command) -> Result<()> {
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(
            |_| Error::new(Code::Unsupported, "This computer has no program to open that."),
        )?;
    // Somebody has to wait for a program that ended, or the system keeps it.
    std::thread::spawn(move || child.wait());
    Ok(())
}
