mod dashboard;
mod nih;
mod storage;
mod tsv;

use reqwest::blocking::Client;
use rusqlite::Connection;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PAGE_PATH: &str = "output/dashboard.html";
const SOURCES: [&str; 2] = [nih::NIEHS_SOURCE, nih::NIAAA_SOURCE];

#[derive(Clone, Debug)]
struct Opportunity {
    source: String,
    source_id: String,
    title: String,
    reward_usd: Option<u32>,
    duration_min: Option<u32>,
    reward_note: Option<String>,
    duration_note: Option<String>,
    format: String,
    eligibility: String,
    url: String,
    registry_id: Option<String>,
    first_seen: u64,
    last_checked: u64,
    last_changed: Option<u64>,
    active: bool,
    change: String,
}

impl Opportunity {
    fn new(source: &str, source_id: String, title: String, url: String) -> Self {
        Self {
            source: source.into(),
            source_id,
            title,
            reward_usd: None,
            duration_min: None,
            reward_note: None,
            duration_note: None,
            format: "See source".into(),
            eligibility: "Eligibility details are not listed".into(),
            url,
            registry_id: None,
            first_seen: 0,
            last_checked: 0,
            last_changed: None,
            active: true,
            change: "New".into(),
        }
    }
}

struct SourceStatus {
    source: String,
    checked_at: Option<u64>,
    last_success: Option<u64>,
    success: Option<bool>,
    records_found: usize,
    message: String,
}

fn now() -> Result<u64, String> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs())
}

fn refresh(conn: &Connection) -> Result<(), String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("research-opportunity-dashboard/0.2 (local student project)")
        .build()
        .map_err(|e| e.to_string())?;
    let mut errors = Vec::new();
    for source in SOURCES {
        let previous_run = storage::latest_run(conn, source)?;
        let (snapshot, note) = match source {
            nih::NIEHS_SOURCE => (
                nih::fetch_niehs(&client),
                "Open listings marked as compensated by NIEHS.",
            ),
            nih::NIAAA_SOURCE => (
                nih::fetch_niaaa(&client),
                "Studies with published compensation on the NIH/NIAAA recruitment page.",
            ),
            _ => unreachable!(),
        };
        let checked = now()?;
        let outcome = snapshot.and_then(|records| {
            let count = records.len();
            storage::apply_snapshot(conn, source, previous_run, checked, &records, note)
                .map(|result| result.map(|counts| format!("Fetched {count} listings. {counts}.")))
        });
        match outcome {
            Ok(Some(message)) => println!("{source}: {message}"),
            Ok(None) => println!("{source}: A concurrent refresh already updated this source."),
            Err(error) => {
                if storage::record_failure(conn, source, previous_run, checked, &error)? {
                    errors.push(source);
                    eprintln!("{source}: {error}. Saved listings were kept.");
                }
            }
        }
    }
    write_page(conn)?;
    println!("Built {PAGE_PATH} from SQLite.");
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} source refresh(es) failed. See {PAGE_PATH} for source status.",
            errors.len()
        ))
    }
}

fn write_page(conn: &Connection) -> Result<(), String> {
    let transaction = storage::begin(conn)?;
    let mut records = storage::read_records(&transaction)?;
    records.retain(|record| record.source != storage::RETIRED_SOURCE);
    let status = storage::source_status(&transaction, &SOURCES)?;
    let page = dashboard::build_page(&records, &status);
    let stage = Path::new(PAGE_PATH).with_extension(format!("{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&stage)
        .map_err(|e| format!("cannot stage dashboard: {e}"))?;
    let written = file.write_all(page.as_bytes());
    drop(file);
    if let Err(error) = written.and_then(|_| fs::rename(&stage, PAGE_PATH)) {
        let _ = fs::remove_file(&stage);
        return Err(format!("cannot write dashboard: {error}"));
    }
    transaction.commit().map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let snapshot_path = match args.as_slice() {
        ["refresh"] | ["build"] => None,
        ["demo"] => Some("fixtures/sample_board.tsv"),
        ["import", path] => Some(*path),
        [] | ["--help"] | ["-h"] => {
            println!("Usage: cargo run -- refresh | demo | import <snapshot.tsv> | build");
            return Ok(());
        }
        _ => {
            return Err("Usage: cargo run -- refresh | demo | import <snapshot.tsv> | build".into())
        }
    };
    let records = snapshot_path
        .map(|path| {
            let text = fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
            tsv::parse_import(&text)
        })
        .transpose()?;
    fs::create_dir_all("output").map_err(|e| e.to_string())?;
    let conn = Connection::open("output/research.sqlite3").map_err(|e| e.to_string())?;
    storage::initialize(&conn, Path::new("output/opportunities.tsv"))?;
    if args == ["refresh"] {
        return refresh(&conn);
    }
    if let Some(records) = records {
        let counts = storage::import(&conn, &records, now()?)?;
        println!("Saved {} listings to SQLite. {counts}.", records.len());
    }
    write_page(&conn)?;
    println!("Built {PAGE_PATH} from SQLite.");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}
