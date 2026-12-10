use super::{Opportunity, SourceStatus};
use reqwest::Url;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::fmt::Write;

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn safe_url(value: &str) -> Option<Url> {
    if value.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(value).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

fn canonical_url(mut url: Url) -> String {
    // Some source directories use different anchors for different studies.
    if url.fragment() == Some("") {
        url.set_fragment(None);
    }
    let is_tracking = |key: &str| {
        let key = key.to_ascii_lowercase();
        key.starts_with("utm_") || matches!(key.as_str(), "fbclid" | "gclid")
    };
    if url.query_pairs().any(|(key, _)| is_tracking(&key)) {
        let retained: Vec<_> = url
            .query_pairs()
            .filter(|(key, _)| !is_tracking(key))
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        url.set_query(None);
        if !retained.is_empty() {
            url.query_pairs_mut().extend_pairs(retained);
        }
    }
    url.into()
}

fn nct_id(value: &str) -> Option<String> {
    let uppercase = value.trim().to_ascii_uppercase();
    let digits = uppercase.strip_prefix("NCT")?;
    (digits.len() == 8 && digits.bytes().all(|digit| digit.is_ascii_digit())).then_some(uppercase)
}

fn registry_id(record: &Opportunity, url: Option<&Url>) -> Option<String> {
    if let Some(id) = record.registry_id.as_deref().and_then(nct_id) {
        return Some(id);
    }
    let url = url?;
    if !matches!(
        url.host_str(),
        Some("clinicaltrials.gov" | "www.clinicaltrials.gov")
    ) {
        return None;
    }
    let mut segments = url.path_segments()?;
    match (segments.next(), segments.next()) {
        (Some("study"), Some(id)) => nct_id(id),
        (Some("ct2"), Some("show")) => nct_id(segments.next()?),
        _ => None,
    }
}

fn group_root(parents: &mut [usize], mut index: usize) -> usize {
    while parents[index] != index {
        parents[index] = parents[parents[index]];
        index = parents[index];
    }
    index
}

fn group_listings(records: &[Opportunity]) -> Vec<Vec<&Opportunity>> {
    let mut parents: Vec<_> = (0..records.len()).collect();
    let mut urls = HashMap::new();
    let mut registries = HashMap::new();
    for (index, record) in records.iter().enumerate() {
        let url = safe_url(&record.url);
        let id = registry_id(record, url.as_ref());
        let url_match = url.and_then(|url| urls.insert(canonical_url(url), index));
        let id_match = id.and_then(|id| registries.insert(id, index));
        for existing in [url_match, id_match].into_iter().flatten() {
            let existing_root = group_root(&mut parents, existing);
            parents[existing_root] = group_root(&mut parents, index);
        }
    }

    let mut locations = HashMap::new();
    let mut groups = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let root = group_root(&mut parents, index);
        let location = *locations.entry(root).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[location].push(record);
    }
    for group in &mut groups {
        group.sort_by_key(|record| {
            let completeness = 4 * u8::from(record.reward_usd.is_some())
                + 2 * u8::from(record.duration_min.is_some())
                + u8::from(matches!(
                    record.format.as_str(),
                    "Remote" | "In person" | "Hybrid"
                ));
            Reverse((record.active, completeness))
        });
    }
    groups
}

fn source_label(source: &str) -> &str {
    if source == "sample_board" {
        "Demo sample (fictional)"
    } else {
        source
    }
}

fn display_reward(record: &Opportunity) -> String {
    display_value(
        record.reward_note.as_deref(),
        record.reward_usd.map(|value| format!("${value}")),
    )
}

fn display_duration(record: &Opportunity) -> String {
    display_value(
        record.duration_note.as_deref(),
        record.duration_min.map(|value| format!("{value} min")),
    )
}

fn display_value(note: Option<&str>, numeric_label: Option<String>) -> String {
    note.map(str::trim)
        .filter(|note| !note.is_empty())
        .map(escape_html)
        .or(numeric_label)
        .unwrap_or_else(|| "Not listed".into())
}

fn number_attribute<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(String::new, |value| value.to_string())
}

fn time_markup(timestamp: Option<u64>) -> String {
    timestamp.map_or_else(
        || "Never".into(),
        |value| format!("<time data-epoch=\"{value}\">{value}</time>"),
    )
}

fn source_panel(source_runs: &[SourceStatus]) -> String {
    let failed = source_runs
        .iter()
        .filter(|run| run.success == Some(false))
        .count();
    let checked = source_runs
        .iter()
        .filter(|run| run.success.is_some())
        .count();
    let summary = if failed > 0 {
        format!("{failed} failed · {checked} checked")
    } else if checked > 0 {
        format!("{checked} checked")
    } else {
        "No checks yet".into()
    };
    let expanded = if failed > 0 { " open" } else { "" };
    let mut panel = format!(
        "<details class=\"source-status\"{expanded}><summary>Source status ({summary})</summary>"
    );
    if source_runs.is_empty() {
        panel.push_str("<p>Run a refresh to check the live sources.</p>");
    } else {
        panel.push_str("<ul class=\"source-list\">");
        for run in source_runs {
            let label = match run.success {
                Some(true) => "Refresh completed",
                Some(false) => "Refresh failed",
                None => "Awaiting first refresh",
            };
            write!(
                panel,
                "<li><strong>{}</strong><br>{label}\
                 <p>Last attempt {}</p><p>Last successful check {}</p>",
                escape_html(source_label(&run.source)),
                time_markup(run.checked_at),
                time_markup(run.last_success),
            )
            .unwrap();
            if run.success == Some(true) {
                write!(panel, "<p>Listings found {}</p>", run.records_found).unwrap();
            }
            if !run.message.is_empty() && run.message != label {
                write!(panel, "<p>{}</p>", escape_html(&run.message)).unwrap();
            }
            panel.push_str("</li>");
        }
        panel.push_str("</ul>");
    }
    panel.push_str("</details>");
    panel
}

fn listing_link(url: Option<&Url>, label: &str) -> String {
    let label = escape_html(label);
    url.map_or_else(
        || label.clone(),
        |url| {
            format!(
                "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{label}</a>",
                escape_html(url.as_str())
            )
        },
    )
}

fn write_alternatives(page: &mut String, group: &[&Opportunity], current: usize) {
    if group.len() < 2 {
        return;
    }
    let count = group.len() - 1;
    let noun = if count == 1 { "listing" } else { "listings" };
    write!(
        page,
        "<details><summary>{count} related {noun}</summary><ul>"
    )
    .unwrap();
    for (index, other) in group.iter().enumerate() {
        if current == index {
            continue;
        }
        write!(
            page,
            "<li>{}<small>{} · {} · {} · {}</small></li>",
            listing_link(safe_url(&other.url).as_ref(), source_label(&other.source)),
            display_reward(other),
            display_duration(other),
            escape_html(&other.format),
            escape_html(&other.change),
        )
        .unwrap();
    }
    page.push_str("</ul></details>");
}

fn write_listing(page: &mut String, group_number: usize, group: &[&Opportunity], index: usize) {
    let record = group[index];
    let url = safe_url(&record.url);
    let label = source_label(&record.source);
    let hidden = if index == 0 && record.active {
        ""
    } else {
        " hidden"
    };
    write!(
        page,
        "<tr{hidden} data-group=\"{group_number}\" data-title=\"{}\" data-source=\"{}\" data-source-label=\"{}\" \
         data-source-id=\"{}\" data-registry=\"{}\" data-reward=\"{}\" data-duration=\"{}\" data-format=\"{}\" \
         data-active=\"{}\" data-change=\"{}\" data-first=\"{}\" data-changed=\"{}\"><td>{}<small>{}</small>",
        escape_html(&record.title),
        escape_html(&record.source),
        escape_html(label),
        escape_html(&record.source_id),
        registry_id(record, url.as_ref()).unwrap_or_default(),
        number_attribute(record.reward_usd),
        number_attribute(record.duration_min),
        escape_html(&record.format),
        record.active,
        escape_html(&record.change),
        record.first_seen,
        number_attribute(record.last_changed),
        listing_link(url.as_ref(), &record.title),
        escape_html(label),
    )
    .unwrap();
    write_alternatives(page, group, index);
    write!(
        page,
        "</td><td>{}</td><td>{}</td><td>{}</td><td>",
        display_reward(record),
        display_duration(record),
        escape_html(&record.format),
    )
    .unwrap();
    let eligibility = escape_html(&record.eligibility);
    if record.eligibility.chars().take(201).count() > 200 {
        write!(
            page,
            "<details><summary>View eligibility</summary><p class=\"eligibility-text\">{eligibility}</p></details>"
        )
        .unwrap();
    } else {
        write!(
            page,
            "<span class=\"eligibility-text\">{eligibility}</span>"
        )
        .unwrap();
    }
    write!(page, "</td><td>{}", escape_html(&record.change)).unwrap();
    if let Some(timestamp) = record.last_changed {
        write!(
            page,
            "<small>Updated {}</small>",
            time_markup(Some(timestamp))
        )
        .unwrap();
    }
    writeln!(
        page,
        "</td><td>{}<small>First seen {}</small></td></tr>",
        time_markup(Some(record.last_checked)),
        time_markup(Some(record.first_seen)),
    )
    .unwrap();
}

pub(super) fn build_page(records: &[Opportunity], source_runs: &[SourceStatus]) -> String {
    let mut page =
        include_str!("page_head.html").replace("<!-- source-panel -->", &source_panel(source_runs));
    for (group_number, group) in group_listings(records).iter().enumerate() {
        for index in 0..group.len() {
            write_listing(&mut page, group_number, group, index);
        }
    }
    page.push_str(include_str!("page_tail.html"));
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listing(source: &str, url: &str) -> Opportunity {
        Opportunity {
            source: source.into(),
            source_id: "study-1".into(),
            title: "A study".into(),
            reward_usd: None,
            duration_min: None,
            reward_note: None,
            duration_note: None,
            registry_id: None,
            format: "See source".into(),
            eligibility: "Adults".into(),
            url: url.into(),
            first_seen: 100,
            last_checked: 200,
            last_changed: Some(150),
            active: true,
            change: "Changed".into(),
        }
    }

    #[test]
    fn group_proven_same_study_across_registry_ids_and_urls() {
        let registry = listing(
            "ClinicalTrials.gov",
            "https://clinicaltrials.gov/study/NCT01234567",
        );
        let mut institutional = listing(
            "Lab",
            "https://lab.example/study?id=2&utm_source=news#eligibility",
        );
        institutional.registry_id = Some("nct01234567".into());
        institutional.reward_usd = Some(50);
        let duplicate = listing("Campus", "https://lab.example/study?id=2#eligibility");
        let separate = listing("Campus", "https://lab.example/study?id=3");
        let records = [duplicate, registry, institutional, separate];
        let groups = group_listings(&records);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].len(), 3);
        assert_eq!(groups[0][0].source, "Lab");
        let page = build_page(&records, &[]);
        assert!(page.contains("2 related listings"));
        assert_eq!(page.matches("<tr data-group=").count(), 2);
        assert_eq!(page.matches("<tr hidden data-group=").count(), 2);
    }

    #[test]
    fn distinct_directory_anchors_are_distinct_listings() {
        let records = [
            listing("Directory", "https://lab.example/studies#study-1"),
            listing("Directory", "https://lab.example/studies#study-2"),
        ];
        assert_eq!(group_listings(&records).len(), 2);
    }

    #[test]
    fn page_escapes_listings_and_run_messages_and_omits_unsafe_links() {
        let mut record = listing("Study \"board\"", "javascript:alert(1)");
        record.title = "<script>alert(1)</script>".into();
        record.eligibility = "Age > 18 & lives nearby".into();
        record.active = false;
        record.change = "Inactive".into();
        let report = SourceStatus {
            source: record.source.clone(),
            checked_at: Some(200),
            last_success: Some(150),
            success: Some(false),
            records_found: 0,
            message: "Unexpected <html>".into(),
        };
        let page = build_page(&[record], &[report]);
        assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(page.contains("Age &gt; 18 &amp; lives nearby"));
        assert!(page.contains("Study &quot;board&quot;"));
        assert!(page.contains("Unexpected &lt;html&gt;"));
        assert!(page.contains("class=\"source-status\" open"));
        assert!(page.contains("<tr hidden data-group="));
        assert!(!page.contains("href=\"javascript:"));
    }
}
