use reqwest::blocking::Client;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::Value;
use std::env;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const INPUT_HEADER: &str =
    "source\tsource_id\ttitle\treward_usd\tduration_min\tformat\teligibility\turl";
const STORE_HEADER: &str = "source\tsource_id\ttitle\treward_usd\tduration_min\tformat\teligibility\turl\tfirst_seen\tlast_checked";
const DB_PATH: &str = "output/research.sqlite3";
const PAGE_PATH: &str = "output/dashboard.html";
const CTG_SOURCE: &str = "ClinicalTrials.gov";
const CTG_URL: &str = "https://clinicaltrials.gov/api/v2/studies?query.term=compensation&filter.overallStatus=RECRUITING&pageSize=100";

#[derive(Clone, Debug)]
struct Opportunity {
    source: String,
    source_id: String,
    title: String,
    reward_usd: Option<u32>,
    duration_min: Option<u32>,
    format: String,
    eligibility: String,
    url: String,
    first_seen: u64,
    last_checked: u64,
}

fn now() -> Result<u64, String> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs())
}

fn database() -> Result<Connection, String> {
    fs::create_dir_all("output").map_err(|e| e.to_string())?;
    let conn = Connection::open(DB_PATH).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         CREATE TABLE IF NOT EXISTS opportunities (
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
         );",
    )
    .map_err(|e| e.to_string())?;

    // Preserve data from the earlier TSV prototype the first time SQLite is created.
    let has_records: bool = conn
        .query_row("SELECT EXISTS(SELECT 1 FROM opportunities)", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if !has_records && Path::new("output/opportunities.tsv").exists() {
        let contents = fs::read_to_string("output/opportunities.tsv").map_err(|e| e.to_string())?;
        let records = parse_stored_tsv(&contents)?;
        save_records(&conn, records, now()?)?;
    }
    Ok(conn)
}

fn parse_tsv(contents: &str) -> Result<Vec<Opportunity>, String> {
    let mut lines = contents.lines();
    if lines.next().unwrap_or("").trim_end_matches('\r') != INPUT_HEADER {
        return Err(format!("wrong column headings; expected: {INPUT_HEADER}"));
    }
    let mut records = Vec::new();
    for (index, raw) in lines.enumerate() {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() { continue; }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 8 || fields.iter().any(|f| f.trim().is_empty()) {
            return Err(format!("line {}: expected eight nonempty tab-separated fields", index + 2));
        }
        let reward = fields[3].parse::<u32>().map_err(|_| format!("line {}: invalid reward", index + 2))?;
        let duration = fields[4].parse::<u32>().map_err(|_| format!("line {}: invalid duration", index + 2))?;
        if reward == 0 || duration == 0 || !matches!(fields[5], "Remote" | "In person" | "Hybrid") {
            return Err(format!("line {}: invalid reward, duration, or format", index + 2));
        }
        if !(fields[7].starts_with("https://") || fields[7].starts_with("http://")) {
            return Err(format!("line {}: url must start with http:// or https://", index + 2));
        }
        records.push(Opportunity {
            source: fields[0].into(), source_id: fields[1].into(), title: fields[2].into(),
            reward_usd: Some(reward), duration_min: Some(duration), format: fields[5].into(),
            eligibility: fields[6].into(), url: fields[7].into(), first_seen: 0, last_checked: 0,
        });
    }
    Ok(records)
}

fn parse_stored_tsv(contents: &str) -> Result<Vec<Opportunity>, String> {
    let mut lines = contents.lines();
    if lines.next().unwrap_or("").trim_end_matches('\r') != STORE_HEADER {
        return Err(format!("wrong stored column headings; expected: {STORE_HEADER}"));
    }
    let mut records = Vec::new();
    for (index, raw) in lines.enumerate() {
        let fields: Vec<&str> = raw.trim_end_matches('\r').split('\t').collect();
        if fields.len() != 10 || fields[..8].iter().any(|f| f.trim().is_empty()) {
            return Err(format!("line {}: expected ten fields in saved TSV", index + 2));
        }
        let reward = fields[3].parse::<u32>().map_err(|_| format!("line {}: invalid reward", index + 2))?;
        let duration = fields[4].parse::<u32>().map_err(|_| format!("line {}: invalid duration", index + 2))?;
        let first_seen = fields[8].parse::<u64>().map_err(|_| format!("line {}: invalid first_seen", index + 2))?;
        let last_checked = fields[9].parse::<u64>().map_err(|_| format!("line {}: invalid last_checked", index + 2))?;
        if reward == 0 || duration == 0 || !matches!(fields[5], "Remote" | "In person" | "Hybrid")
            || !(fields[7].starts_with("https://") || fields[7].starts_with("http://")) {
            return Err(format!("line {}: invalid saved listing", index + 2));
        }
        records.push(Opportunity {
            source: fields[0].into(), source_id: fields[1].into(), title: fields[2].into(),
            reward_usd: Some(reward), duration_min: Some(duration), format: fields[5].into(),
            eligibility: fields[6].into(), url: fields[7].into(), first_seen, last_checked,
        });
    }
    Ok(records)
}

fn save_records(conn: &Connection, records: Vec<Opportunity>, checked: u64) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    save_records_tx(&tx, records, checked)?;
    tx.commit().map_err(|e| e.to_string())
}

fn save_records_tx(tx: &Transaction<'_>, records: Vec<Opportunity>, checked: u64) -> Result<(), String> {
    for record in records {
        let first_seen: Option<u64> = tx.query_row(
            "SELECT first_seen FROM opportunities WHERE source=?1 AND source_id=?2",
            params![record.source, record.source_id], |row| row.get(0),
        ).optional().map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO opportunities (source,source_id,title,reward_usd,duration_min,format,eligibility,url,first_seen,last_checked)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)
             ON CONFLICT(source,source_id) DO UPDATE SET title=excluded.title,reward_usd=excluded.reward_usd,
             duration_min=excluded.duration_min,format=excluded.format,eligibility=excluded.eligibility,
             url=excluded.url,last_checked=excluded.last_checked",
            params![record.source, record.source_id, record.title, record.reward_usd, record.duration_min,
                record.format, record.eligibility, record.url,
                first_seen.unwrap_or(if record.first_seen == 0 { checked } else { record.first_seen })],
        ).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn json_string(value: &Value, path: &[&str]) -> Option<String> {
    let mut current = value;
    for key in path { current = current.get(*key)?; }
    current.as_str().map(str::to_owned)
}

fn fetch_clinicaltrials() -> Result<Vec<Opportunity>, String> {
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("research-opportunity-dashboard/0.2 (local student project)")
        .build().map_err(|e| e.to_string())?;
    let response = client.get(CTG_URL).send().map_err(|e| format!("ClinicalTrials.gov request failed: {e}"))?;
    if !response.status().is_success() { return Err(format!("ClinicalTrials.gov returned {}", response.status())); }
    let body: Value = response.json().map_err(|e| format!("invalid ClinicalTrials.gov JSON: {e}"))?;
    let studies = body.get("studies").and_then(Value::as_array)
        .ok_or_else(|| "ClinicalTrials.gov response did not contain studies".to_string())?;
    let checked = now()?;
    let mut records = Vec::new();
    for study in studies {
        let Some(id) = json_string(study, &["protocolSection", "identificationModule", "nctId"]) else { continue; };
        let Some(title) = json_string(study, &["protocolSection", "identificationModule", "briefTitle"]) else { continue; };
        let eligibility = json_string(study, &["protocolSection", "eligibilityModule", "eligibilityCriteria"])
            .unwrap_or_else(|| "Eligibility details are not listed".into());
        records.push(Opportunity {
            source: CTG_SOURCE.into(), source_id: id.clone(), title,
            // ClinicalTrials.gov has no consistently structured compensation field.
            reward_usd: None, duration_min: None,
            // The registry does not provide a consistent remote/in-person field.
            format: "See source".into(),
            eligibility, url: format!("https://clinicaltrials.gov/study/{id}"),
            first_seen: 0, last_checked: checked,
        });
    }
    Ok(records)
}

fn record_source_run(conn: &Connection, success: bool, count: usize, message: &str) -> Result<(), String> {
    conn.execute("INSERT INTO source_runs(source,checked_at,success,records_found,message) VALUES (?1,?2,?3,?4,?5)",
        params![CTG_SOURCE, now()?, success, count, message]).map_err(|e| e.to_string())?;
    Ok(())
}

fn read_records(conn: &Connection) -> Result<Vec<Opportunity>, String> {
    let mut stmt = conn.prepare("SELECT source,source_id,title,reward_usd,duration_min,format,eligibility,url,last_checked FROM opportunities ORDER BY source,title")
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |row| Ok(Opportunity {
        source: row.get(0)?, source_id: row.get(1)?, title: row.get(2)?, reward_usd: row.get(3)?,
        duration_min: row.get(4)?, format: row.get(5)?, eligibility: row.get(6)?, url: row.get(7)?,
        first_seen: 0, last_checked: row.get(8)?,
    })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

fn escape_html(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;").replace('\'', "&#39;")
}

fn build_page(records: &[Opportunity]) -> String {
    let mut page = String::from(include_str!("page_head.html"));
    for r in records {
        let reward = r.reward_usd.map(|v| format!("${v}")).unwrap_or_else(|| "Not listed".into());
        let duration = r.duration_min.map(|v| format!("{v} min")).unwrap_or_else(|| "Not listed".into());
        page.push_str(&format!(
            "<tr data-title=\"{}\" data-reward=\"{}\" data-duration=\"{}\" data-format=\"{}\"><td><a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a><small>{}</small></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"checked\" data-time=\"{}\">{}</td></tr>\n",
            escape_html(&r.title.to_lowercase()), r.reward_usd.unwrap_or(0), r.duration_min.unwrap_or(u32::MAX),
            escape_html(&r.format), escape_html(&r.url), escape_html(&r.title), escape_html(&r.source),
            reward, duration, escape_html(&r.format), escape_html(&r.eligibility), r.last_checked, r.last_checked
        ));
    }
    page.push_str(include_str!("page_tail.html"));
    page
}

fn write_page(conn: &Connection) -> Result<(), String> {
    fs::write(PAGE_PATH, build_page(&read_records(conn)?)).map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let conn = database()?;
    match args.get(1).map(String::as_str) {
        Some("refresh") if args.len() == 2 => {
            match fetch_clinicaltrials() {
                Ok(records) => {
                    let count = records.len();
                    save_records(&conn, records, now()?)?;
                    record_source_run(&conn, true, count, "Refresh completed")?;
                    write_page(&conn)?;
                    println!("Fetched {count} recruiting studies mentioning compensation from {CTG_SOURCE}.");
                }
                Err(error) => {
                    record_source_run(&conn, false, 0, &error)?;
                    write_page(&conn)?;
                    return Err(format!("{error}. Existing saved studies were kept."));
                }
            }
        }
        Some("demo") if args.len() == 2 => {
            let records = parse_tsv(&fs::read_to_string("fixtures/sample_board.tsv").map_err(|e| e.to_string())?)?;
            let count = records.len();
            save_records(&conn, records, now()?)?;
            write_page(&conn)?;
            println!("Saved {count} sample listings and built {PAGE_PATH}.");
        }
        Some("import") if args.len() == 3 => {
            let records = parse_tsv(&fs::read_to_string(&args[2]).map_err(|e| format!("cannot read {}: {e}", args[2]))?)?;
            let count = records.len();
            save_records(&conn, records, now()?)?;
            write_page(&conn)?;
            println!("Saved {count} listings to SQLite and built {PAGE_PATH}.");
        }
        Some("build") if args.len() == 2 => {
            write_page(&conn)?;
            println!("Built {PAGE_PATH} from SQLite.");
        }
        _ => println!("Usage: cargo run -- refresh | demo | import <snapshot.tsv> | build"),
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}
