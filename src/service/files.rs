//! The text of the files that tell each system to run the background job.
//!
//! These functions only make text, so every kind of path can be tested.

/// Written into each file, so we never touch one that somebody else made.
pub const MARKER: &str = "Made by Skill Difference";

/// macOS gives background programs a very short PATH. Git's sign-in helpers are
/// often in one of the first two folders.
const MAC_PATH: &str = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";

/// A LaunchAgent for macOS.
pub fn launch_agent(label: &str, program: &str) -> String {
    let (label, program) = (xml(label), xml(program));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- {MARKER} -->
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{program}</string>
    <string>background</string>
  </array>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>{MAC_PATH}</string>
  </dict>
  <key>StartInterval</key>
  <integer>3600</integer>
  <key>ProcessType</key>
  <string>Background</string>
</dict>
</plist>
"#
    )
}

/// The job for systemd on Linux.
pub fn systemd_service(program: &str) -> String {
    let program = systemd_quote(program);
    format!(
        "# {MARKER}
[Unit]
Description=Skill Difference background check

[Service]
Type=oneshot
ExecStart={program} background
"
    )
}

/// Says when systemd runs the job.
pub fn systemd_timer() -> String {
    format!(
        "# {MARKER}
[Unit]
Description=Run Skill Difference every hour

[Timer]
OnStartupSec=5min
OnUnitActiveSec=1h

[Install]
WantedBy=timers.target
"
    )
}

/// A task for the Windows Task Scheduler.
pub fn windows_task(program: &str) -> String {
    let program = xml(program);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>{MARKER}</Description>
  </RegistrationInfo>
  <Triggers>
    <TimeTrigger>
      <Repetition>
        <Interval>PT1H</Interval>
      </Repetition>
      <StartBoundary>2026-01-01T00:00:00</StartBoundary>
      <Enabled>true</Enabled>
    </TimeTrigger>
  </Triggers>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT1H</ExecutionTimeLimit>
  </Settings>
  <Actions>
    <Exec>
      <Command>"{program}"</Command>
      <Arguments>background</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// Windows expects this file as UTF-16 with a mark at the start.
pub fn utf16(text: &str) -> Vec<u8> {
    let with_mark = format!("\u{feff}{}", text.replace('\n', "\r\n"));
    with_mark.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// systemd gives `\`, `"` and `%` a meaning inside quotes.
fn systemd_quote(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%");
    format!("\"{text}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_characters_in_a_path_are_escaped() {
        let path = "/Users/a b/R&D <1>/skill\"difference";
        let escaped = "/Users/a b/R&amp;D &lt;1&gt;/skill&quot;difference";
        let agent = launch_agent("label", path);
        assert!(agent.contains(&format!("<string>{escaped}</string>\n    <string>background<")));
        assert!(windows_task(path).contains(&format!("<Command>\"{escaped}\"</Command>")));

        let service = systemd_service("/home/50%/a \"b\"\\c");
        assert!(service.contains("ExecStart=\"/home/50%%/a \\\"b\\\"\\\\c\" background\n"));
    }

    #[test]
    fn every_file_says_who_made_it_and_runs_hourly() {
        let files = [
            (launch_agent("l", "p"), "<integer>3600</integer>"),
            (systemd_timer(), "OnUnitActiveSec=1h"),
            (windows_task("p"), "<Interval>PT1H</Interval>"),
            (systemd_service("p"), "Type=oneshot"),
        ];
        for (text, expected) in files {
            assert!(text.contains(MARKER) && text.contains(expected), "{text}");
        }
    }

    #[test]
    fn utf16_starts_with_the_mark() {
        assert_eq!(utf16("a\n"), [0xff, 0xfe, b'a', 0, b'\r', 0, b'\n', 0]);
    }
}
