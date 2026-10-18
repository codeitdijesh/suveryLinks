use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const INPUT_HEADER: &str =
    "source\tsource_id\ttitle\treward_usd\tduration_min\tformat\teligibility\turl";
const STORE_HEADER: &str = "source\tsource_id\ttitle\treward_usd\tduration_min\tformat\teligibility\turl\tfirst_seen\tlast_checked";
const STORE_PATH: &str = "output/opportunities.tsv";
const PAGE_PATH: &str = "output/dashboard.html";

#[derive(Clone, Debug, Eq, PartialEq)]
struct Opportunity {
    source: String,
    source_id: String,
    title: String,
    reward_usd: u32,
    duration_min: u32,
    format: String,
    eligibility: String,
    url: String,
    first_seen: u64,
    last_checked: u64,
}

impl Opportunity {
    fn key(&self) -> (String, String) {
        (self.source.clone(), self.source_id.clone())
    }

    fn same_listing(&self, other: &Self) -> bool {
        self.title == other.title
            && self.reward_usd == other.reward_usd
            && self.duration_min == other.duration_min
            && self.format == other.format
            && self.eligibility == other.eligibility
            && self.url == other.url
    }
}

#[derive(Default, Debug, Eq, PartialEq)]
struct ImportCounts {
    added: usize,
    changed: usize,
    unchanged: usize,
}

fn parse_row(line: &str, line_number: usize, stored: bool) -> Result<Opportunity, String> {
    let fields: Vec<&str> = line.split('\t').collect();
    let wanted = if stored { 10 } else { 8 };
    if fields.len() != wanted {
        return Err(format!(
            "line {line_number}: expected {wanted} tab-separated fields"
        ));
    }
    if fields.iter().any(|field| field.trim().is_empty()) {
        return Err(format!("line {line_number}: a required field is empty"));
    }
    let reward_usd = fields[3]
        .parse::<u32>()
        .map_err(|_| format!("line {line_number}: reward_usd must be a whole number"))?;
    let duration_min = fields[4]
        .parse::<u32>()
        .map_err(|_| format!("line {line_number}: duration_min must be a whole number"))?;
    if reward_usd == 0 || duration_min == 0 {
        return Err(format!(
            "line {line_number}: reward and duration must be positive"
        ));
    }
    if !matches!(fields[5], "Remote" | "In person" | "Hybrid") {
        return Err(format!(
            "line {line_number}: format must be Remote, In person, or Hybrid"
        ));
    }
    if !(fields[7].starts_with("https://") || fields[7].starts_with("http://")) {
        return Err(format!(
            "line {line_number}: url must start with http:// or https://"
        ));
    }
    let (first_seen, last_checked) = if stored {
        let first = fields[8]
            .parse::<u64>()
            .map_err(|_| format!("line {line_number}: invalid first_seen"))?;
        let last = fields[9]
            .parse::<u64>()
            .map_err(|_| format!("line {line_number}: invalid last_checked"))?;
        (first, last)
    } else {
        (0, 0)
    };
    Ok(Opportunity {
        source: fields[0].to_string(),
        source_id: fields[1].to_string(),
        title: fields[2].to_string(),
        reward_usd,
        duration_min,
        format: fields[5].to_string(),
        eligibility: fields[6].to_string(),
        url: fields[7].to_string(),
        first_seen,
        last_checked,
    })
}

fn parse_snapshot(contents: &str, stored: bool) -> Result<Vec<Opportunity>, String> {
    let mut lines = contents.lines();
    let header = lines.next().unwrap_or("").trim_end_matches('\r');
    let expected = if stored { STORE_HEADER } else { INPUT_HEADER };
    if header != expected {
        return Err(format!("wrong column headings; expected: {expected}"));
    }
    let mut records = Vec::new();
    let mut keys = HashSet::new();
    for (index, raw) in lines.enumerate() {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let record = parse_row(line, index + 2, stored)?;
        if !keys.insert(record.key()) {
            return Err(format!(
                "line {}: duplicate source and source_id",
                index + 2
            ));
        }
        records.push(record);
    }
    Ok(records)
}

fn merge(
    existing: Vec<Opportunity>,
    incoming: Vec<Opportunity>,
    now: u64,
) -> (Vec<Opportunity>, ImportCounts) {
    let mut by_key: BTreeMap<(String, String), Opportunity> = existing
        .into_iter()
        .map(|item| (item.key(), item))
        .collect();
    let mut counts = ImportCounts::default();
    for mut item in incoming {
        let key = item.key();
        if let Some(old) = by_key.get(&key) {
            if old.same_listing(&item) {
                counts.unchanged += 1;
            } else {
                counts.changed += 1;
            }
            item.first_seen = old.first_seen;
        } else {
            counts.added += 1;
            item.first_seen = now;
        }
        item.last_checked = now;
        by_key.insert(key, item);
    }
    (by_key.into_values().collect(), counts)
}

fn serialize(records: &[Opportunity]) -> String {
    let mut out = format!("{STORE_HEADER}\n");
    for r in records {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            r.source,
            r.source_id,
            r.title,
            r.reward_usd,
            r.duration_min,
            r.format,
            r.eligibility,
            r.url,
            r.first_seen,
            r.last_checked
        ));
    }
    out
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn build_page(records: &[Opportunity]) -> String {
    let mut page = String::from(include_str!("page_head.html"));
    for r in records {
        page.push_str(&format!(
            "<tr data-title=\"{}\" data-reward=\"{}\" data-duration=\"{}\" data-format=\"{}\"><td><a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a><small>{}</small></td><td>${}</td><td>{} min</td><td>{}</td><td>{}</td><td class=\"checked\" data-time=\"{}\">{}</td></tr>\n",
            escape_html(&r.title.to_lowercase()), r.reward_usd, r.duration_min,
            escape_html(&r.format), escape_html(&r.url), escape_html(&r.title),
            escape_html(&r.source), r.reward_usd, r.duration_min,
            escape_html(&r.format), escape_html(&r.eligibility),
            r.last_checked, r.last_checked
        ));
    }
    page.push_str(include_str!("page_tail.html"));
    page
}

fn saved_records() -> Result<Vec<Opportunity>, String> {
    if !Path::new(STORE_PATH).exists() {
        return Ok(Vec::new());
    }
    let contents = fs::read_to_string(STORE_PATH).map_err(|e| e.to_string())?;
    parse_snapshot(&contents, true)
}

fn write_page(records: &[Opportunity]) -> Result<(), String> {
    fs::create_dir_all("output").map_err(|e| e.to_string())?;
    fs::write(PAGE_PATH, build_page(records)).map_err(|e| e.to_string())
}

fn import(path: &str) -> Result<(), String> {
    let contents = fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let incoming = parse_snapshot(&contents, false)?;
    let existing = saved_records()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let (records, counts) = merge(existing, incoming, now);
    fs::create_dir_all("output").map_err(|e| e.to_string())?;
    fs::write(STORE_PATH, serialize(&records)).map_err(|e| e.to_string())?;
    write_page(&records)?;
    println!(
        "Imported {path}: {} new, {} changed, {} unchanged. {} total saved.",
        counts.added,
        counts.changed,
        counts.unchanged,
        records.len()
    );
    println!("Open {PAGE_PATH} in a browser.");
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    match args.as_slice() {
        [_, command] if command == "demo" => import("fixtures/sample_board.tsv"),
        [_, command, path] if command == "import" => import(path),
        [_, command] if command == "build" => {
            let records = saved_records()?;
            write_page(&records)?;
            println!("Built {PAGE_PATH} with {} listings.", records.len());
            Ok(())
        }
        _ => {
            println!("Usage: cargo run --offline -- demo | import <snapshot.tsv> | build");
            Ok(())
        }
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(title: &str) -> Opportunity {
        Opportunity {
            source: "board".into(),
            source_id: "1".into(),
            title: title.into(),
            reward_usd: 20,
            duration_min: 30,
            format: "Remote".into(),
            eligibility: "Adults".into(),
            url: "https://example.org/1".into(),
            first_seen: 0,
            last_checked: 0,
        }
    }

    #[test]
    fn merge_tracks_new_unchanged_and_changed() {
        let (saved, counts) = merge(vec![], vec![one("Original")], 100);
        assert_eq!(
            counts,
            ImportCounts {
                added: 1,
                changed: 0,
                unchanged: 0
            }
        );
        let (saved, counts) = merge(saved, vec![one("Original")], 200);
        assert_eq!(counts.unchanged, 1);
        assert_eq!(saved[0].first_seen, 100);
        let (saved, counts) = merge(saved, vec![one("Updated")], 300);
        assert_eq!(counts.changed, 1);
        assert_eq!(saved[0].first_seen, 100);
        assert_eq!(saved[0].last_checked, 300);
    }

    #[test]
    fn snapshot_rejects_duplicate_keys() {
        let line = "board\t1\tStudy\t20\t30\tRemote\tAdults\thttps://example.org/1";
        let contents = format!("{INPUT_HEADER}\n{line}\n{line}\n");
        assert!(parse_snapshot(&contents, false)
            .unwrap_err()
            .contains("duplicate"));
    }

    #[test]
    fn page_escapes_listing_text() {
        let mut item = one("<script>alert('x')</script>");
        item.last_checked = 123;
        let page = build_page(&[item]);
        assert!(page.contains("&lt;script&gt;"));
        assert!(!page.contains("<script>alert('x')</script>"));
    }
}
