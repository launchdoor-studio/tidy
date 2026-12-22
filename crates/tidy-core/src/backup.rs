//! Backup archives: a consistent database snapshot plus the copied attachments.
use crate::error::{invalid, Error, Result};
use crate::model::Job;
use crate::store::{Store, SCHEMA_VERSION};
use crate::time::stamp;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

#[derive(Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub app: String,
    pub schema: i64,
    pub created_at: String,
    pub secrets: bool,
    pub events: i64,
}

struct TempDir(PathBuf);
impl TempDir {
    fn new(home: &Path) -> Result<TempDir> {
        let d = home.join(format!("tmp-{}", crate::store::new_id()));
        std::fs::create_dir_all(&d)?;
        Ok(TempDir(d))
    }
}
impl Drop for TempDir {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

pub fn create(store: &Store, dest: &Path, secrets: bool) -> Result<Manifest> {
    let tmp = TempDir::new(&store.home)?;
    let snap = tmp.0.join("tidy.db");
    store.conn.execute("VACUUM INTO ?1", [snap.to_string_lossy()])?;
    let db = rusqlite::Connection::open(&snap)?;
    if !secrets {
        let jobs: Vec<(String, String)> = db.prepare("SELECT id, job FROM events WHERE job IS NOT NULL")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, job) in jobs {
            let mut j: Job = serde_json::from_str(&job)?;
            j.env.values_mut().for_each(|v| *v = None);
            db.execute("UPDATE events SET job = ?2 WHERE id = ?1", [&id, &serde_json::to_string(&j)?])?;
        }
        // Rewrite the file so the removed values don't linger in free pages.
        db.execute_batch("VACUUM")?;
    }
    let events = db.query_row("SELECT count(*) FROM events", [], |r| r.get(0))?;
    let files: Vec<String> = db.prepare("SELECT DISTINCT path FROM attachments WHERE linked = 0")?
        .query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    drop(db);
    let manifest = Manifest { app: "tidy".into(), schema: SCHEMA_VERSION, created_at: stamp(Utc::now()), secrets, events };

    // Build beside the destination and rename, so a failure never leaves a broken backup.
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let result = (|| -> Result<()> {
        let mut z = zip::ZipWriter::new(File::create(&part)?);
        let opt = SimpleFileOptions::default().large_file(true).unix_permissions(0o600);
        z.start_file("manifest.json", opt)?;
        z.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
        z.start_file("tidy.db", opt)?;
        std::io::copy(&mut File::open(&snap)?, &mut z)?;
        for f in files {
            // A copy deleted by hand shouldn't block backing up everything else.
            let Ok(mut src) = File::open(store.home.join(&f)) else { continue };
            // Videos and images are already compressed.
            z.start_file(f, opt.compression_method(zip::CompressionMethod::Stored))?;
            std::io::copy(&mut src, &mut z)?;
        }
        z.finish()?.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&part, dest)?;
        Ok(())
    })();
    if result.is_err() { let _ = std::fs::remove_file(&part); }
    result.map(|_| manifest)
}

/// Replaces all data with a backup. Works while other processes have the database open,
/// and saves the current data first. Returns the manifest and that safety copy's path.
pub fn restore(store: &mut Store, src: &Path) -> Result<(Manifest, PathBuf)> {
    let mut zip = zip::ZipArchive::new(File::open(src).map_err(|_| Error::NotFound(format!("Backup not found: {}", src.display())))?)
        .map_err(|_| Error::Invalid("That file isn't a Tidy backup.".into()))?;
    let mut text = String::new();
    zip.by_name("manifest.json").map_err(|_| Error::Invalid("That file isn't a Tidy backup.".into()))?.read_to_string(&mut text)?;
    let manifest: Manifest = serde_json::from_str(&text)?;
    if manifest.app != "tidy" { return invalid("That file isn't a Tidy backup."); }
    if manifest.schema > SCHEMA_VERSION { return invalid("This backup was made by a newer version of Tidy."); }

    let tmp = TempDir::new(&store.home)?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_dir() { continue; }
        let Some(name) = f.enclosed_name() else { return invalid("The backup contains an unsafe path."); };
        if name != Path::new("tidy.db") && name != Path::new("manifest.json") && !name.starts_with("attachments") { continue; }
        let to = tmp.0.join(name);
        std::fs::create_dir_all(to.parent().unwrap())?;
        std::io::copy(&mut f, &mut File::create(to)?)?;
    }
    let snap = tmp.0.join("tidy.db");
    if !snap.is_file() { return invalid("The backup has no database in it."); }
    {
        let db = rusqlite::Connection::open(&snap)?;
        let ok: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        if ok != "ok" { return invalid("The backup's database is damaged."); }
        // An absolute or climbing path here would read outside the data folder.
        let paths: Vec<String> = db.prepare("SELECT path FROM attachments WHERE linked = 0")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        if paths.iter().any(|p| !p.starts_with("attachments/") || p.split('/').any(|c| c == "..")) {
            return invalid("The backup contains an unsafe path.");
        }
    }

    let dir = store.home.join("backups");
    std::fs::create_dir_all(&dir)?;
    let safety = dir.join(format!("before-restore-{}.tidybackup", Utc::now().format("%Y%m%d-%H%M%S")));
    create(store, &safety, true)?;

    let from = tmp.0.join("attachments");
    if from.is_dir() {
        for d in std::fs::read_dir(&from)?.flatten() {
            let to = store.home.join("attachments").join(d.file_name());
            if !to.exists() { std::fs::rename(d.path(), &to)?; }
        }
    }
    let secrets: Vec<(String, String)> = store.conn.prepare("SELECT id, job FROM events WHERE job IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;

    store.conn.execute("ATTACH ?1 AS bak", [snap.to_string_lossy()])?;
    let done = store.tx(|s| {
        if s.conn.query_row("SELECT EXISTS (SELECT 1 FROM main.runs WHERE status = 'running')", [], |r| r.get::<_, bool>(0))? {
            return Err(Error::Conflict("A job is running. Wait for it or stop it, then restore.".into()));
        }
        for t in ["notices", "runs", "occurrences", "attachments", "events", "calendars", "settings"] {
            s.conn.execute(&format!("DELETE FROM main.{t}"), [])?;
        }
        // Notices stay behind: replaying old ones would fire notifications again.
        for t in ["settings", "calendars", "events", "attachments", "occurrences", "runs"] {
            s.conn.execute(&format!("INSERT INTO main.{t} SELECT * FROM bak.{t}"), [])?;
        }
        let now = stamp(Utc::now());
        // Restored jobs start from now instead of catching up on the time in between.
        s.conn.execute("UPDATE main.events SET cursor = ?1", [&now])?;
        s.conn.execute("UPDATE main.runs SET status = 'interrupted', finished_at = ?1 WHERE status = 'running'", [&now])?;
        s.set_setting("reminder_cursor", &now)?;
        for (id, old) in &secrets {
            let Ok(e) = s.event(id) else { continue };
            let (Some(mut j), Ok(old)) = (e.job, serde_json::from_str::<Job>(old)) else { continue };
            for (k, v) in j.env.iter_mut().filter(|(_, v)| v.is_none()) { *v = old.env.get(k).cloned().flatten(); }
            s.conn.execute("UPDATE main.events SET job = ?2 WHERE id = ?1", [id, &serde_json::to_string(&j)?])?;
        }
        Ok(())
    });
    store.conn.execute("DETACH bak", [])?;
    done?;
    store.sweep_files();
    Ok((manifest, safety))
}
