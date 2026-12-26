//! What the finished program accepts as a backup address. Whole backups are
//! tested in `src/backup/tests.rs`.

use skill_difference::app::App;
use skill_difference::backup;
use skill_difference::error::Code;
use tempfile::TempDir;

fn app() -> (TempDir, App) {
    let home = TempDir::new().unwrap();
    let app = App::open(home.path()).unwrap();
    (home, app)
}

#[test]
fn refuses_unusual_addresses_before_git_sees_them() {
    let (_home, app) = app();
    for url in [
        "",
        "--upload-pack=evil",
        "ext::sh -c evil",
        "file:///tmp/repo",
        "/tmp/repo",
        "../repo",
        "C:\\repo",
        "http://github.com/a/b",
        "git://github.com/a/b",
        "ssh://-oProxyCommand=evil/x",
        "-oProxyCommand=evil:x",
        "https://github.com/",
        "https://a.b/c?token=x",
    ] {
        let error = backup::connect(&app, url, None, true).unwrap_err();
        assert_eq!(error.code, Code::Invalid, "{url}");
    }
    assert!(!app.data.join("backup").exists());
}

#[test]
fn a_password_in_the_address_is_refused_and_not_repeated() {
    let (_home, app) = app();
    for url in [
        "https://me:hunter2@github.com/a/b",
        "https://ghp_hunter2@github.com/a/b",
        "ssh://me:hunter2@host/a",
    ] {
        let error = backup::connect(&app, url, None, true).unwrap_err();
        assert!(error.message.contains("credential helper"), "{error}");
        assert!(!error.to_string().contains("hunter2"));
    }
}

#[test]
fn works_without_a_connection() {
    let (_home, app) = app();
    assert!(!backup::is_connected(&app).unwrap());
    assert_eq!(backup::run(&app).unwrap_err().code, Code::Invalid);
    let error = backup::resolve(&app, "x", backup::Keep::Mine).unwrap_err();
    assert_eq!(error.code, Code::NotFound);
    assert!(backup::history(&app).unwrap().is_empty());
    backup::disconnect(&app).unwrap();
    let status = backup::status(&app).unwrap();
    assert!(!status.connected && status.pending == 0 && !status.device.is_empty());
}
