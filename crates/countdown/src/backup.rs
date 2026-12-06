//! An online copy of the live database, safe while the server writes.

use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Copies the database at `db` to `out` with SQLite's online backup
/// API. The source is opened read-only, so a missing file is an error
/// rather than a new empty database. The copy goes through a scratch
/// file in the temp dir, which is removed afterwards.
pub fn copy_to(db: &Path, out: &mut impl Write) -> Result<(), String> {
    let source = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("can't open database {}: {e}", db.display()))?;
    let scratch = Scratch::new();
    copy_pages(&source, &scratch.0)?;
    let bytes = std::fs::read(&scratch.0).map_err(|e| format!("can't read the copy: {e}"))?;
    out.write_all(&bytes)
        .and_then(|()| out.flush())
        .map_err(|e| format!("can't write the copy: {e}"))
}

fn copy_pages(source: &Connection, dest: &Path) -> Result<(), String> {
    let mut target = Connection::open(dest).map_err(|e| format!("can't create the copy: {e}"))?;
    let backup = Backup::new(source, &mut target).map_err(|e| format!("backup failed: {e}"))?;
    backup
        .run_to_completion(256, Duration::from_millis(50), None)
        .map_err(|e| format!("backup failed: {e}"))
}

/// A scratch file path, deleted on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Scratch {
        let name = format!("countdown-backup-{}.db", std::process::id());
        Scratch(std::env::temp_dir().join(name))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let mut path = self.0.clone().into_os_string();
            path.push(suffix);
            let _ = std::fs::remove_file(path);
        }
    }
}
