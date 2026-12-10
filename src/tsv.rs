use super::Opportunity;
use reqwest::Url;
use std::collections::HashSet;

const IMPORT_HEADER: &str =
    "source\tsource_id\ttitle\treward_usd\tduration_min\tformat\teligibility\turl";
const LEGACY_HEADER: &str =
    "source\tsource_id\ttitle\treward_usd\tduration_min\tformat\teligibility\turl\tfirst_seen\tlast_checked";

pub(super) fn parse_import(contents: &str) -> Result<Vec<Opportunity>, String> {
    parse(contents, false)
}

pub(super) fn parse_legacy(contents: &str) -> Result<Vec<Opportunity>, String> {
    parse(contents, true)
}

fn parse(contents: &str, legacy: bool) -> Result<Vec<Opportunity>, String> {
    let contents = contents.trim_start_matches('\u{feff}');
    let mut lines = contents.lines();
    let (header, width) = if legacy {
        (LEGACY_HEADER, 10)
    } else {
        (IMPORT_HEADER, 8)
    };
    if lines.next() != Some(header) {
        return Err(format!("wrong TSV column headings; expected: {header}"));
    }
    let mut records = Vec::new();
    let mut keys = HashSet::new();
    for (index, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let line_no = index + 2;
        let fields: Vec<&str> = line.split('\t').map(str::trim).collect();
        if fields.len() != width || [0, 1, 2, 7].iter().any(|&i| fields[i].is_empty()) {
            return Err(format!(
                "line {line_no}: expected {width} fields and a source, ID, title, and URL"
            ));
        }
        if !keys.insert((fields[0], fields[1])) {
            return Err(format!(
                "line {line_no}: duplicate listing {}/{}",
                fields[0], fields[1]
            ));
        }
        if !valid_link(fields[7]) {
            return Err(format!("line {line_no}: expected a valid HTTP(S) URL"));
        }
        let mut record = Opportunity::new(
            fields[0],
            fields[1].into(),
            fields[2].into(),
            fields[7].into(),
        );
        record.reward_usd = optional_number(fields[3], "reward", line_no)?;
        record.duration_min = optional_number(fields[4], "duration", line_no)?;
        match fields[5] {
            "" | "See source" => {}
            "Remote" | "In person" | "Hybrid" => record.format = fields[5].into(),
            _ => return Err(format!("line {line_no}: invalid participation format")),
        }
        if !fields[6].is_empty() {
            record.eligibility = fields[6].into();
        }
        if legacy {
            record.first_seen = fields[8]
                .parse()
                .map_err(|_| format!("line {line_no}: invalid first_seen"))?;
            record.last_checked = fields[9]
                .parse()
                .map_err(|_| format!("line {line_no}: invalid last_checked"))?;
        }
        records.push(record);
    }
    Ok(records)
}

fn optional_number(value: &str, field: &str, line_no: usize) -> Result<Option<u32>, String> {
    if value.is_empty() {
        return Ok(None);
    }
    value
        .parse::<u32>()
        .ok()
        .filter(|number| *number > 0)
        .map(Some)
        .ok_or_else(|| format!("line {line_no}: {field} must be a positive integer"))
}

pub(super) fn valid_link(value: &str) -> bool {
    Url::parse(value).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_and_duplicate_snapshots() {
        let row = "Test\t42\tSurvey\t25\t5\tRemote\tAdults\thttps://example.org/42";
        assert!(parse_import(&format!("{IMPORT_HEADER}\n{row}\n{row}")).is_err());
        assert!(parse_import(&format!(
            "{IMPORT_HEADER}\n{}",
            row.replace("https://", "javascript:")
        ))
        .is_err());
    }

    #[test]
    fn allows_missing_comparison_fields() {
        let input =
            format!("{IMPORT_HEADER}\r\nLab\t42\tStudy\t\t\t\t\thttps://example.org/42\r\n");
        let records = parse_import(&input).unwrap();
        assert_eq!(records[0].reward_usd, None);
        assert_eq!(records[0].duration_min, None);
        assert_eq!(records[0].format, "See source");
    }
}
