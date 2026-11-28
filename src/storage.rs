use crate::{
    config::{Paths, private_dir},
    providers::Provider,
};
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, time::Duration};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub song: String,
    pub artist: String,
    pub album: Option<String>,
    pub provider: Provider,
    pub url: String,
    pub mood: String,
    pub reason: Option<String>,
    pub timestamp: i64,
    pub action: String,
    pub session_id: Option<String>,
    pub feedback: Option<String>,
}
#[derive(Clone, Debug)]
pub struct WrappedEntry {
    pub song: String,
    pub artist: String,
    pub mood: String,
    pub session_id: Option<String>,
}
pub fn wrapped_entries(connection: &Connection, start: i64, end: i64) -> Result<Vec<WrappedEntry>> {
    let mut statement = connection.prepare("SELECT song,artist,mood,session_id FROM history WHERE timestamp >= ?1 AND timestamp <= ?2 ORDER BY timestamp DESC,id DESC")?;
    let rows = statement.query_map(params![start, end], |row| {
        Ok(WrappedEntry {
            song: row.get(0)?,
            artist: row.get(1)?,
            mood: row.get(2)?,
            session_id: row.get(3)?,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}
pub fn connect(paths: &Paths) -> Result<Connection> {
    private_dir(&paths.data_dir)?;
    let database = paths.database();
    let mut connection = Connection::open(&database).context("Cannot open local history")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&database, fs::Permissions::from_mode(0o600))?;
    }
    connection.busy_timeout(Duration::from_secs(5))?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > 3 {
        bail!("Unsupported history schema version {version}");
    }
    if version < 2 {
        transaction.execute_batch("CREATE TABLE IF NOT EXISTS history (id INTEGER PRIMARY KEY, song TEXT NOT NULL, artist TEXT NOT NULL, album TEXT, provider TEXT NOT NULL, url TEXT NOT NULL, mood TEXT NOT NULL, reason TEXT, timestamp INTEGER NOT NULL, action TEXT NOT NULL, session_id TEXT, feedback TEXT, normalized_song TEXT NOT NULL, normalized_artist TEXT NOT NULL); CREATE TABLE IF NOT EXISTS state (key TEXT PRIMARY KEY, value INTEGER NOT NULL); CREATE TABLE history_v2 (id INTEGER PRIMARY KEY AUTOINCREMENT, song TEXT NOT NULL, artist TEXT NOT NULL, album TEXT, provider TEXT NOT NULL, url TEXT NOT NULL, mood TEXT NOT NULL, reason TEXT, timestamp INTEGER NOT NULL, action TEXT NOT NULL, session_id TEXT, feedback TEXT, normalized_song TEXT NOT NULL, normalized_artist TEXT NOT NULL); INSERT INTO history_v2 SELECT * FROM history; DROP TABLE history; ALTER TABLE history_v2 RENAME TO history; CREATE INDEX history_time ON history(timestamp); PRAGMA user_version=2;")?;
    }
    if version < 3 {
        transaction.execute_batch("CREATE TABLE duplicate_fingerprints (fingerprint BLOB PRIMARY KEY, timestamp INTEGER NOT NULL); CREATE INDEX duplicate_time ON duplicate_fingerprints(timestamp);")?;
        {
            let mut statement =
                transaction.prepare("SELECT id,song,artist,timestamp FROM history")?;
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })?;
            for row in rows {
                let (id, song, artist, timestamp) = row?;
                let song = normalized_identity(&song);
                let artist = normalized_identity(&artist);
                transaction.execute(
                    "UPDATE history SET normalized_song=?1,normalized_artist=?2 WHERE id=?3",
                    params![song, artist, id],
                )?;
                record_fingerprint(&transaction, &song, &artist, timestamp)?;
            }
        }
        transaction.pragma_update(None, "user_version", 3)?;
    }
    transaction.commit()?;
    Ok(connection)
}
pub fn list(connection: &Connection, limit: u32) -> Result<Vec<HistoryEntry>> {
    let mut statement = connection.prepare("SELECT id,song,artist,album,provider,url,mood,reason,timestamp,action,session_id,feedback FROM history ORDER BY id DESC LIMIT ?1")?;
    let rows = statement.query_map([limit.min(1000)], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, String>(6)?,
            row.get::<_, Option<String>>(7)?,
            row.get::<_, i64>(8)?,
            row.get::<_, String>(9)?,
            row.get::<_, Option<String>>(10)?,
            row.get::<_, Option<String>>(11)?,
        ))
    })?;
    rows.map(|row| {
        let (
            id,
            song,
            artist,
            album,
            provider,
            url,
            mood,
            reason,
            timestamp,
            action,
            session_id,
            feedback,
        ) = row?;
        Ok(HistoryEntry {
            id,
            song,
            artist,
            album,
            provider: serde_json::from_str(&provider).context("Invalid provider in history")?,
            url,
            mood,
            reason,
            timestamp,
            action,
            session_id,
            feedback,
        })
    })
    .collect()
}
pub(crate) fn normalized_identity(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .nfc()
        .collect()
}
pub fn fingerprint(song: &str, artist: &str) -> Vec<u8> {
    let song = normalized_identity(song);
    let artist = normalized_identity(artist);
    Sha256::digest(format!("{}:{song}{artist}", song.len()).as_bytes()).to_vec()
}
pub fn record_fingerprint(
    connection: &Connection,
    song: &str,
    artist: &str,
    timestamp: i64,
) -> Result<()> {
    connection.execute(
        "INSERT INTO duplicate_fingerprints(fingerprint,timestamp) VALUES (?1,?2) ON CONFLICT(fingerprint) DO UPDATE SET timestamp=MAX(timestamp,excluded.timestamp)",
        params![fingerprint(song, artist), timestamp],
    )?;
    Ok(())
}
pub fn expire(
    connection: &Connection,
    retention_days: u32,
    duplicate_window_days: u32,
    now: i64,
) -> Result<()> {
    connection.execute(
        "DELETE FROM history WHERE timestamp < ?1",
        [now.saturating_sub(i64::from(retention_days) * 86400)],
    )?;
    connection.execute(
        "DELETE FROM duplicate_fingerprints WHERE timestamp < ?1",
        [now.saturating_sub(i64::from(duplicate_window_days) * 86400)],
    )?;
    Ok(())
}
pub fn find(connection: &Connection, id: i64) -> Result<HistoryEntry> {
    list(connection, 1000)?
        .into_iter()
        .find(|entry| entry.id == id)
        .context("Recommendation not found among the most recent 1000 entries")
}
pub fn last(connection: &Connection) -> Result<HistoryEntry> {
    list(connection, 1)?
        .into_iter()
        .next()
        .context("No recommendations yet")
}
pub fn cooldown_timestamp(connection: &Connection) -> Result<Option<i64>> {
    Ok(connection
        .query_row(
            "SELECT value FROM state WHERE key='last_recommendation'",
            [],
            |row| row.get(0),
        )
        .optional()?)
}
pub fn feedback(connection: &Connection, id: i64, value: &str) -> Result<()> {
    if value != "like" && value != "dislike" {
        bail!("Invalid feedback");
    }
    if connection.execute(
        "UPDATE history SET feedback=?1 WHERE id=?2",
        params![value, id],
    )? == 0
    {
        bail!("Recommendation not found");
    }
    Ok(())
}
pub fn clear(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "BEGIN IMMEDIATE; DELETE FROM history; DELETE FROM duplicate_fingerprints; COMMIT;",
    )?;
    Ok(())
}
