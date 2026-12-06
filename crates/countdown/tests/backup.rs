//! `countdown backup -`: an online copy of the live database on stdout.

use countdown::store::Store;
use std::process::Command;

#[test]
fn backup_writes_a_copy_of_the_live_database_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("live.db");
    // Kept open, like the running server's connection.
    let store = Store::open(&db).unwrap();
    let mut template = store.templates().unwrap().remove(0);
    template.id = 0;
    template.name = "Backup check".into();
    template.is_default = false;
    store.save_template(&template).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_countdown"))
        .args(["backup", "-"])
        .env("COUNTDOWN_DB", &db)
        .env_remove("COUNTDOWN_API_TOKEN")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let copy = dir.path().join("copy.db");
    std::fs::write(&copy, &output.stdout).unwrap();
    let restored = Store::open(&copy).unwrap();
    assert!(restored.template_by_name("Backup check").unwrap().is_some());
}

#[test]
fn backup_of_a_missing_database_fails_without_creating_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("missing.db");
    let output = Command::new(env!("CARGO_BIN_EXE_countdown"))
        .args(["backup", "-"])
        .env("COUNTDOWN_DB", &db)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!db.exists());
}
