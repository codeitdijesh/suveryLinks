use super::{tsv, Opportunity, SourceStatus};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::Path;

const LISTING_FIELDS: &str = "source, source_id, title, reward_usd, duration_min, reward_note,
    duration_note, format, eligibility, url, registry_id, first_seen, last_checked, last_changed,
    active, change_kind";
pub(super) const RETIRED_SOURCE: &str = "ClinicalTrials.gov";

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    new: usize,
    changed: usize,
    unchanged: usize,
    inactive: usize,
}

impl fmt::Display for Counts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} new, {} changed, {} unchanged, {} marked inactive",
            self.new, self.changed, self.unchanged, self.inactive
        )
    }
}

pub(super) fn begin(conn: &Connection) -> Result<Transaction<'_>, String> {
    Transaction::new_unchecked(conn, TransactionBehavior::Immediate).map_err(|e| e.to_string())
}

pub(super) fn initialize(conn: &Connection, legacy_path: &Path) -> Result<(), String> {
    let tx = begin(conn)?;
    let version: u32 = tx
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if version > 2 {
        return Err(format!("unsupported SQLite schema version {version}"));
    }
    if version == 0 {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS opportunities (
                 source TEXT NOT NULL,
                 source_id TEXT NOT NULL,
                 title TEXT NOT NULL,
                 reward_usd INTEGER,
                 duration_min INTEGER,
                 format TEXT NOT NULL,
                 eligibility TEXT NOT NULL,
                 url TEXT NOT NULL,
                 first_seen INTEGER NOT NULL,
                 last_checked INTEGER NOT NULL,
                 PRIMARY KEY (source, source_id)
             );
             CREATE TABLE IF NOT EXISTS source_runs (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 source TEXT NOT NULL,
                 checked_at INTEGER NOT NULL,
                 success INTEGER NOT NULL,
                 records_found INTEGER NOT NULL,
                 message TEXT NOT NULL
             );
             ALTER TABLE opportunities ADD COLUMN reward_note TEXT;
             ALTER TABLE opportunities ADD COLUMN duration_note TEXT;
             ALTER TABLE opportunities ADD COLUMN registry_id TEXT;
             ALTER TABLE opportunities ADD COLUMN last_changed INTEGER;
             ALTER TABLE opportunities ADD COLUMN active INTEGER NOT NULL DEFAULT 1;
             ALTER TABLE opportunities ADD COLUMN change_kind TEXT NOT NULL DEFAULT 'Previously saved';
             CREATE INDEX IF NOT EXISTS source_runs_source_id ON source_runs(source, id DESC);",
        ).map_err(|e| e.to_string())?;
        let has_records: bool = tx
            .query_row("SELECT EXISTS(SELECT 1 FROM opportunities)", [], |row| {
                row.get(0)
            })
            .map_err(|e| e.to_string())?;
        if !has_records {
            match fs::read_to_string(legacy_path) {
                Ok(text) => insert_legacy(&tx, &text)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("cannot read legacy TSV: {e}")),
            }
        }
    }
    if version < 2 {
        tx.execute(
            "UPDATE opportunities SET active = 0, change_kind = 'Inactive',
             last_changed = MAX(last_checked, unixepoch()) WHERE source = ?1 AND active = 1",
            [RETIRED_SOURCE],
        )
        .map_err(|e| e.to_string())?;
        tx.pragma_update(None, "user_version", 2)
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

fn insert_legacy(tx: &Transaction<'_>, text: &str) -> Result<(), String> {
    for mut record in tsv::parse_legacy(text)? {
        record.change = "Previously saved".into();
        write_listing(tx, &record)?;
    }
    Ok(())
}

fn listing_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Opportunity> {
    Ok(Opportunity {
        source: row.get(0)?,
        source_id: row.get(1)?,
        title: row.get(2)?,
        reward_usd: row.get(3)?,
        duration_min: row.get(4)?,
        reward_note: row.get(5)?,
        duration_note: row.get(6)?,
        format: row.get(7)?,
        eligibility: row.get(8)?,
        url: row.get(9)?,
        registry_id: row.get(10)?,
        first_seen: row.get(11)?,
        last_checked: row.get(12)?,
        last_changed: row.get(13)?,
        active: row.get(14)?,
        change: row.get(15)?,
    })
}

pub(super) fn read_records(conn: &Connection) -> Result<Vec<Opportunity>, String> {
    let mut query = conn
        .prepare(&format!(
            "SELECT {LISTING_FIELDS} FROM opportunities ORDER BY source, title, source_id"
        ))
        .map_err(|e| e.to_string())?;
    let rows = query
        .query_map([], listing_from_row)
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

fn write_listing(tx: &Transaction<'_>, record: &Opportunity) -> Result<(), String> {
    tx.execute(
        &format!(
            "INSERT INTO opportunities ({LISTING_FIELDS})
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
             ON CONFLICT(source,source_id) DO UPDATE SET title=excluded.title,
                 reward_usd=excluded.reward_usd, duration_min=excluded.duration_min,
                 reward_note=excluded.reward_note, duration_note=excluded.duration_note,
                 format=excluded.format, eligibility=excluded.eligibility, url=excluded.url,
                 registry_id=excluded.registry_id, last_checked=excluded.last_checked,
                 last_changed=excluded.last_changed, active=excluded.active, change_kind=excluded.change_kind"
        ),
        params![
            record.source, record.source_id, record.title, record.reward_usd,
            record.duration_min, record.reward_note, record.duration_note, record.format,
            record.eligibility, record.url, record.registry_id, record.first_seen,
            record.last_checked, record.last_changed, record.active, record.change,
        ],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

fn same_listing(left: &Opportunity, right: &Opportunity) -> bool {
    left.title == right.title
        && left.reward_usd == right.reward_usd
        && left.duration_min == right.duration_min
        && left.reward_note == right.reward_note
        && left.duration_note == right.duration_note
        && left.format == right.format
        && left.eligibility == right.eligibility
        && left.url == right.url
        && left.registry_id == right.registry_id
}

fn save_listing(
    tx: &Transaction<'_>,
    incoming: &Opportunity,
    previous: Option<&Opportunity>,
    checked: u64,
    counts: &mut Counts,
) -> Result<(), String> {
    let mut record = incoming.clone();
    record.active = true;
    record.last_checked = checked;
    let change = match previous {
        None => {
            record.first_seen = checked;
            record.last_changed = Some(checked);
            counts.new += 1;
            "New"
        }
        Some(old) => {
            record.first_seen = old.first_seen;
            record.last_checked = checked.max(old.last_checked);
            if old.active && same_listing(old, &record) {
                record.last_changed = old.last_changed;
                counts.unchanged += 1;
                "Unchanged"
            } else {
                record.last_changed = Some(record.last_checked);
                counts.changed += 1;
                "Changed"
            }
        }
    };
    record.change = change.into();
    write_listing(tx, &record)
}

pub(super) fn import(
    conn: &Connection,
    records: &[Opportunity],
    checked: u64,
) -> Result<Counts, String> {
    let tx = begin(conn)?;
    let mut read = tx
        .prepare(&format!(
            "SELECT {LISTING_FIELDS} FROM opportunities WHERE source = ?1 AND source_id = ?2"
        ))
        .map_err(|e| e.to_string())?;
    let mut counts = Counts::default();
    for record in records {
        let old = read
            .query_row(params![record.source, record.source_id], listing_from_row)
            .optional()
            .map_err(|e| e.to_string())?;
        save_listing(&tx, record, old.as_ref(), checked, &mut counts)?;
    }
    drop(read);
    tx.commit().map_err(|e| e.to_string())?;
    Ok(counts)
}

pub(super) fn latest_run(conn: &Connection, source: &str) -> Result<Option<i64>, String> {
    conn.query_row(
        "SELECT id FROM source_runs WHERE source = ?1 ORDER BY id DESC LIMIT 1",
        [source],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub(super) fn apply_snapshot(
    conn: &Connection,
    source: &str,
    previous_run: Option<i64>,
    checked: u64,
    records: &[Opportunity],
    note: &str,
) -> Result<Option<Counts>, String> {
    let mut incoming_ids = HashSet::new();
    for record in records {
        if record.source != source
            || record.source_id.trim().is_empty()
            || record.title.trim().is_empty()
            || !tsv::valid_link(&record.url)
        {
            return Err("invalid listing in source snapshot".into());
        }
        if !incoming_ids.insert(record.source_id.as_str()) {
            return Err(format!("duplicate source ID {}", record.source_id));
        }
    }
    let tx = begin(conn)?;
    if latest_run(&tx, source)? != previous_run {
        return Ok(None);
    }
    let mut query = tx
        .prepare(&format!(
            "SELECT {LISTING_FIELDS} FROM opportunities WHERE source = ?1"
        ))
        .map_err(|e| e.to_string())?;
    let old = query
        .query_map([source], listing_from_row)
        .map_err(|e| e.to_string())?
        .map(|row| row.map(|listing| (listing.source_id.clone(), listing)))
        .collect::<Result<HashMap<_, _>, _>>()
        .map_err(|e| e.to_string())?;
    drop(query);

    let mut counts = Counts::default();
    for record in records {
        save_listing(
            &tx,
            record,
            old.get(&record.source_id),
            checked,
            &mut counts,
        )?;
    }
    let mut deactivate = tx
        .prepare(
            "UPDATE opportunities SET active = 0, change_kind = 'Inactive',
         last_changed = MAX(last_checked, ?1) WHERE source = ?2 AND source_id = ?3",
        )
        .map_err(|e| e.to_string())?;
    for (id, record) in &old {
        if record.active && !incoming_ids.contains(id.as_str()) {
            deactivate
                .execute(params![checked, source, id])
                .map_err(|e| e.to_string())?;
            counts.inactive += 1;
        }
    }
    drop(deactivate);
    insert_run(
        &tx,
        source,
        checked,
        true,
        records.len(),
        &format!("{counts}. {note}"),
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(Some(counts))
}

pub(super) fn record_failure(
    conn: &Connection,
    source: &str,
    previous_run: Option<i64>,
    checked: u64,
    message: &str,
) -> Result<bool, String> {
    let tx = begin(conn)?;
    if latest_run(&tx, source)? != previous_run {
        return Ok(false);
    }
    insert_run(&tx, source, checked, false, 0, message)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

fn insert_run(
    tx: &Transaction<'_>,
    source: &str,
    checked: u64,
    success: bool,
    count: usize,
    message: &str,
) -> Result<(), String> {
    tx.execute(
        "INSERT INTO source_runs(source, checked_at, success, records_found, message)
         VALUES (?1,?2,?3,?4,?5)",
        params![source, checked, success, count, message],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub(super) fn source_status(
    conn: &Connection,
    sources: &[&str],
) -> Result<Vec<SourceStatus>, String> {
    let mut latest = conn
        .prepare(
            "SELECT checked_at, success, records_found, message FROM source_runs
         WHERE source = ?1 ORDER BY id DESC LIMIT 1",
        )
        .map_err(|e| e.to_string())?;
    let mut successful = conn
        .prepare(
            "SELECT checked_at, message FROM source_runs
         WHERE source = ?1 AND success = 1 ORDER BY id DESC LIMIT 1",
        )
        .map_err(|e| e.to_string())?;
    let mut statuses = Vec::new();
    for source in sources {
        let mut status = latest
            .query_row([source], |row| {
                Ok(SourceStatus {
                    source: (*source).into(),
                    checked_at: row.get(0)?,
                    last_success: None,
                    success: row.get(1)?,
                    records_found: row.get(2)?,
                    message: row.get(3)?,
                })
            })
            .optional()
            .map_err(|e| e.to_string())?
            .unwrap_or_else(|| SourceStatus {
                source: (*source).into(),
                checked_at: None,
                last_success: None,
                success: None,
                records_found: 0,
                message: "Run refresh to collect listings from this source.".into(),
            });
        if let Some((checked, message)) = successful
            .query_row([source], |row| {
                Ok((row.get::<_, u64>(0)?, row.get::<_, String>(1)?))
            })
            .optional()
            .map_err(|e| e.to_string())?
        {
            status.last_success = Some(checked);
            if status.success == Some(false) {
                status
                    .message
                    .push_str(&format!(" Previous successful refresh: {message}"));
            }
        }
        statuses.push(status);
    }
    Ok(statuses)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        initialize(&conn, Path::new("missing-legacy-test-file.tsv")).unwrap();
        conn
    }

    fn listing(source: &str, id: &str) -> Opportunity {
        Opportunity::new(
            source,
            id.into(),
            format!("Study {id}"),
            format!("https://example.org/{id}"),
        )
    }

    fn snapshot(conn: &Connection, source: &str, checked: u64, records: &[Opportunity]) -> Counts {
        let previous = latest_run(conn, source).unwrap();
        apply_snapshot(conn, source, previous, checked, records, "Source note")
            .unwrap()
            .unwrap()
    }

    #[test]
    fn records_new_changed_unchanged_inactive_and_reopened_listings() {
        let conn = database();
        let mut first = listing("A", "1");
        let second = listing("A", "2");
        let third = listing("B", "3");
        assert_eq!(
            snapshot(&conn, "A", 100, &[first.clone(), second.clone()]).new,
            2
        );
        snapshot(&conn, "B", 110, std::slice::from_ref(&third));
        assert_eq!(
            snapshot(&conn, "A", 200, &[first.clone(), second.clone()]).unchanged,
            2
        );
        let read = read_records(&conn).unwrap();
        assert_eq!(
            (
                read[0].first_seen,
                read[0].last_checked,
                read[0].last_changed
            ),
            (100, 200, Some(100))
        );
        first.reward_usd = Some(45);
        let counts = snapshot(&conn, "A", 300, std::slice::from_ref(&first));
        assert_eq!(
            counts,
            Counts {
                changed: 1,
                inactive: 1,
                ..Counts::default()
            }
        );
        let read = read_records(&conn).unwrap();
        assert_eq!(
            (
                read[0].first_seen,
                read[0].last_checked,
                read[0].last_changed
            ),
            (100, 300, Some(300))
        );
        assert_eq!(
            (read[1].active, read[1].last_checked, read[1].last_changed),
            (false, 200, Some(300))
        );
        assert!(read[2].active);
        assert_eq!(snapshot(&conn, "A", 400, &[first, second]).changed, 1);
        assert_eq!(read_records(&conn).unwrap()[1].change, "Changed");
    }

    #[test]
    fn failed_or_superseded_snapshot_keeps_source_data() {
        let conn = database();
        let record = listing("A", "1");
        snapshot(&conn, "A", 100, std::slice::from_ref(&record));
        let previous = latest_run(&conn, "A").unwrap();
        assert!(apply_snapshot(&conn, "A", previous, 200, &[record.clone(), record], "").is_err());
        assert!(record_failure(&conn, "A", previous, 200, "Network timeout").unwrap());
        assert!(apply_snapshot(&conn, "A", previous, 201, &[], "")
            .unwrap()
            .is_none());
        let saved = read_records(&conn).unwrap();
        assert_eq!(saved.len(), 1);
        assert!(saved[0].active);
        assert_eq!(saved[0].last_checked, 100);
        let status = source_status(&conn, &["A"]).unwrap().pop().unwrap();
        assert_eq!(
            (status.success, status.checked_at, status.last_success),
            (Some(false), Some(200), Some(100))
        );
        assert!(status.message.contains("Network timeout"));
    }

    #[test]
    fn rolls_back_snapshot_when_success_cannot_be_logged() {
        let conn = database();
        conn.execute_batch(
            "CREATE TRIGGER deny_run BEFORE INSERT ON source_runs
                            BEGIN SELECT RAISE(ABORT, 'test failure'); END;",
        )
        .unwrap();
        assert!(apply_snapshot(&conn, "A", None, 100, &[listing("A", "1")], "").is_err());
        assert!(read_records(&conn).unwrap().is_empty());
    }

    #[test]
    fn preserves_both_legacy_timestamps_and_upgrades_existing_sqlite() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE opportunities (
                source TEXT, source_id TEXT, title TEXT, reward_usd INTEGER, duration_min INTEGER,
                format TEXT, eligibility TEXT, url TEXT, first_seen INTEGER, last_checked INTEGER,
                PRIMARY KEY (source, source_id)
             );
             INSERT INTO opportunities VALUES
                 ('saved', '1', 'Existing study', 20, 10, 'Remote', 'Adults', 'https://example.org/1', 10, 30);",
        ).unwrap();
        initialize(&conn, Path::new("missing-legacy-test-file.tsv")).unwrap();
        initialize(&conn, Path::new("missing-legacy-test-file.tsv")).unwrap();
        let tx = begin(&conn).unwrap();
        insert_legacy(&tx, "source\tsource_id\ttitle\treward_usd\tduration_min\tformat\teligibility\turl\tfirst_seen\tlast_checked\nlegacy\t2\tOld study\t20\t10\tRemote\tAdults\thttps://example.org/2\t11\t31").unwrap();
        tx.commit().unwrap();
        let records = read_records(&conn).unwrap();
        assert_eq!((records[0].first_seen, records[0].last_checked), (11, 31));
        assert_eq!((records[1].first_seen, records[1].last_checked), (10, 30));
        assert!(records
            .iter()
            .all(|row| row.active && row.change == "Previously saved"));
    }

    #[test]
    fn archives_retired_api_listings_and_keeps_other_sources_active() {
        let conn = database();
        conn.pragma_update(None, "user_version", 1).unwrap();
        snapshot(&conn, RETIRED_SOURCE, 100, &[listing(RETIRED_SOURCE, "1")]);
        snapshot(&conn, "NIH NIEHS", 100, &[listing("NIH NIEHS", "2")]);

        initialize(&conn, Path::new("missing-legacy-test-file.tsv")).unwrap();

        let records = read_records(&conn).unwrap();
        assert_eq!(records.len(), 2);
        assert!(!records[0].active);
        assert_eq!(records[0].change, "Inactive");
        assert_eq!(records[0].last_checked, 100);
        assert!(records[1].active);
        assert!(latest_run(&conn, RETIRED_SOURCE).unwrap().is_some());
    }
}
