use super::Opportunity;
use reqwest::{blocking::Client, Url};
use scraper::{Element, ElementRef, Html, Selector};
use std::collections::{HashMap, HashSet};

pub(super) const NIEHS_SOURCE: &str = "NIH NIEHS";
pub(super) const NIAAA_SOURCE: &str = "NIH NIAAA";
const NIEHS_URL: &str = "https://joinastudy.niehs.nih.gov/studies";
const NIAAA_URL: &str = "https://www.niaaa.nih.gov/join-study";
const PEGS_EN: &str = "/studies/pegs";
const PEGS_ES: &str =
    "/studies/el-estudio-personalizado-sobre-los-factores-ambientales-y-los-genes";

pub(super) fn fetch_niehs(client: &Client) -> Result<Vec<Opportunity>, String> {
    parse_niehs(&fetch_html(client, NIEHS_URL)?)
}

pub(super) fn fetch_niaaa(client: &Client) -> Result<Vec<Opportunity>, String> {
    parse_niaaa(&fetch_html(client, NIAAA_URL)?)
}

fn fetch_html(client: &Client, url: &str) -> Result<String, String> {
    client
        .get(url)
        .send()
        .and_then(|response| response.error_for_status())
        .and_then(|response| response.text())
        .map_err(|error| error.to_string())
}

fn selector(pattern: &str) -> Selector {
    Selector::parse(pattern).expect("valid study page selector")
}

fn element_text(element: ElementRef<'_>) -> String {
    let text: String = element.text().collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_niehs(html: &str) -> Result<Vec<Opportunity>, String> {
    let page = Html::parse_document(html);
    let cards = selector(".clns-studycard-wrapper");
    let links = selector("a.studycard-item_link[href]");
    let titles = selector(".studycard_upper_title");
    let criteria = selector(".studycard_criteria_item");
    let labels = selector("strong");
    let base = Url::parse(NIEHS_URL).expect("valid NIEHS URL");
    let mut seen = HashSet::new();
    let mut records = Vec::new();

    for card in page.select(&cards) {
        let link = card
            .select(&links)
            .next()
            .and_then(|element| element.value().attr("href"))
            .ok_or("NIEHS study card is missing a link")?;
        let url = base.join(link).map_err(|error| error.to_string())?;
        let path = url.path();
        if url.origin() != base.origin() || !path.starts_with("/studies/") || path == "/studies/" {
            return Err("NIEHS study card has an unexpected link".into());
        }
        if !seen.insert(path.to_owned()) {
            return Err(format!("NIEHS repeated the study path {path}"));
        }
        let title = card
            .select(&titles)
            .next()
            .map(element_text)
            .filter(|text| !text.is_empty())
            .ok_or("NIEHS study card is missing a title")?;
        let mut values = HashMap::new();
        for item in card.select(&criteria) {
            let label = item
                .select(&labels)
                .next()
                .map(element_text)
                .ok_or("NIEHS study criterion is missing a label")?;
            let item_text = element_text(item);
            let value = item_text
                .strip_prefix(&label)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or("NIEHS study criterion is missing a value")?;
            if values.insert(label, value.to_owned()).is_some() {
                return Err("NIEHS study card has a repeated criterion".into());
            }
        }
        let criterion = |label| {
            values
                .get(label)
                .map(String::as_str)
                .ok_or_else(|| format!("NIEHS study card is missing its {label} field"))
        };
        let status = criterion("Status")?;
        let compensation = criterion("Compensation")?;
        let age = criterion("Age")?;
        let sex = criterion("Sex")?;
        let location = criterion("Location")?;
        if !matches!(status, "Open" | "Closed" | "Paused" | "Not Recruiting")
            || !matches!(compensation, "Yes" | "No")
        {
            return Err("NIEHS returned an unrecognized study status or compensation value".into());
        }
        if status != "Open" || compensation != "Yes" {
            continue;
        }

        let mut record = Opportunity::new(NIEHS_SOURCE, path.to_owned(), title, url.to_string());
        record.reward_note = Some("Compensation provided. Amount unspecified.".into());
        record.eligibility = format!("Age {age} · Sex {sex} · {location}");
        match location.to_ascii_lowercase().as_str() {
            "online" | "remote" => record.format = "Remote".into(),
            "in person" => record.format = "In person".into(),
            "hybrid" => record.format = "Hybrid".into(),
            _ => {}
        }
        records.push(record);
    }

    if seen.is_empty() || seen.len() != page.select(&links).count() {
        return Err("NIEHS study list is missing or incomplete".into());
    }

    // NIEHS publishes two translations of the same PEGS study under different paths.
    if records.iter().any(|record| record.source_id == PEGS_EN) {
        records.retain(|record| record.source_id != PEGS_ES);
    } else if let Some(translation) = records
        .iter_mut()
        .find(|record| record.source_id == PEGS_ES)
    {
        translation.source_id = PEGS_EN.into();
    }

    Ok(records)
}

fn parse_niaaa(html: &str) -> Result<Vec<Opportunity>, String> {
    let page = Html::parse_document(html);
    let paragraphs = selector("p");
    let links = selector("a[href]");
    let headings = selector("h2[id]");
    let contents = page
        .select(&paragraphs)
        .find(|element| element_text(*element) == "Browse Selected Studies:")
        .and_then(|element| element.next_sibling_element())
        .filter(|element| element.value().name() == "ul")
        .ok_or("NIAAA study index is missing")?;
    let mut seen = HashSet::new();
    let mut records = Vec::new();

    for link in contents.select(&links) {
        let study_id = link
            .value()
            .attr("href")
            .and_then(|href| href.strip_prefix('#'))
            .filter(|id| {
                !id.is_empty()
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
            .ok_or("NIAAA study index has an unexpected link")?;
        if !seen.insert(study_id) {
            return Err(format!("NIAAA repeated the study identifier {study_id}"));
        }
        let heading = page
            .select(&headings)
            .find(|element| element.value().id() == Some(study_id))
            .ok_or_else(|| format!("NIAAA study section {study_id} is missing"))?;
        if let Some(record) = niaaa_study(study_id, heading, &links)? {
            records.push(record);
        }
    }

    if seen.is_empty() {
        return Err("NIAAA study index has no recognizable entries".into());
    }
    Ok(records)
}

fn niaaa_study(
    study_id: &str,
    heading: ElementRef<'_>,
    links: &Selector,
) -> Result<Option<Opportunity>, String> {
    let title = element_text(heading);
    let mut paragraphs = Vec::new();
    let mut section = heading.next_sibling_element();
    let mut registry_id = None;
    let mut eligibility = Vec::new();
    let mut eligibility_list = false;
    while let Some(element) = section {
        let name = element.value().name();
        if name == "h2" {
            break;
        }
        let text = element_text(element);
        if name == "ul" && eligibility_list {
            let items = selector("li");
            eligibility.extend(element.select(&items).map(element_text));
        }
        eligibility_list = false;
        if name == "p" {
            for link in element.select(links) {
                if let Some(nct) = clinical_trials_id(element_text(link).as_str()) {
                    if registry_id.as_deref().is_some_and(|current| current != nct) {
                        return Err(format!(
                            "NIAAA study {study_id} has conflicting registry IDs"
                        ));
                    }
                    registry_id = Some(nct.to_owned());
                }
            }
            eligibility_list =
                text.ends_with(':') && text.to_ascii_lowercase().contains("eligible");
            paragraphs.push(text);
        }
        section = element.next_sibling_element();
    }
    if title.is_empty() || paragraphs.len() < 2 || registry_id.is_none() {
        return Err(format!("NIAAA study section {study_id} is incomplete"));
    }

    let reward = paragraphs
        .iter()
        .flat_map(|paragraph| paragraph.split(". "))
        .filter_map(compensation)
        .max_by_key(|(amount, _)| amount.is_some());
    let Some((reward, reward_note)) = reward else {
        return Ok(None);
    };
    let url = format!("{NIAAA_URL}#{study_id}");
    let mut record = Opportunity::new(NIAAA_SOURCE, study_id.into(), title, url);
    record.registry_id = registry_id;
    record.reward_usd = reward;
    record.reward_note = Some(reward_note);

    for sentence in paragraphs
        .iter()
        .flat_map(|paragraph| paragraph.split(". "))
    {
        let lower = sentence.to_ascii_lowercase();
        if (lower.starts_with("the study is enrolling")
            || lower.starts_with("who can participate")
            || lower.starts_with("to join, you must")
            || lower.starts_with("you may be eligible")
            || lower.starts_with("you may not be eligible")
            || lower.starts_with("you cannot take part"))
            && !sentence.ends_with(':')
        {
            eligibility.push(sentence.trim_end_matches('.').to_owned());
        }
    }
    if !eligibility.is_empty() {
        record.eligibility = eligibility.join(". ");
    }

    let summary = paragraphs.join(" ").to_ascii_lowercase();
    if summary.contains("study is entirely online") {
        record.format = "Remote".into();
    } else if summary.contains("bethesda") || summary.contains("inpatient alcohol treatment clinic")
    {
        record.format = "In person".into();
    }
    let durations: Vec<_> = paragraphs
        .iter()
        .flat_map(|paragraph| {
            let mut previous = "";
            paragraph.split(". ").filter_map(move |sentence| {
                let prior = std::mem::replace(&mut previous, sentence);
                let sentence = sentence.trim_end_matches('.');
                mentions_duration(sentence).then(|| compact_duration(sentence, prior))
            })
        })
        .collect();
    if !durations.is_empty() {
        record.duration_note = Some(durations.join(". "));
    }
    if let [duration] = durations.as_slice() {
        record.duration_min = exact_minutes(duration);
    }
    Ok(Some(record))
}

fn clinical_trials_id(text: &str) -> Option<&str> {
    let digits = text.strip_prefix("NCT")?;
    (digits.len() == 8 && digits.bytes().all(|byte| byte.is_ascii_digit())).then_some(text)
}

fn compensation(sentence: &str) -> Option<(Option<u32>, String)> {
    let lower = sentence.to_ascii_lowercase();
    if !lower.contains("compensat")
        || [
            "no compensation",
            "not compensated",
            "not be compensated",
            "not provided",
        ]
        .iter()
        .any(|phrase| lower.contains(phrase))
    {
        return None;
    }
    if let Some((_, after_sign)) = sentence.split_once('$') {
        let end = after_sign
            .find(|character: char| {
                !character.is_ascii_digit() && character != ',' && character != '.'
            })
            .unwrap_or(after_sign.len());
        let amount = after_sign[..end]
            .trim_end_matches(['.', ','])
            .replace(',', "");
        if amount.is_empty() || amount.parse::<f64>().ok() == Some(0.0) {
            return None;
        }
        let dollars = amount.parse::<u32>().ok();
        return Some((dollars, sentence.trim().to_owned()));
    }
    (lower.contains("provided")
        || lower.contains("available")
        || lower.contains("receive compensation"))
    .then(|| (None, "Compensation listed. Amount unspecified.".into()))
}

fn mentions_duration(sentence: &str) -> bool {
    let lower = sentence.to_ascii_lowercase();
    if lower.starts_with("during the first ") {
        return false;
    }
    if ["compensat", "eligible", "for more", "per week", "years old"]
        .iter()
        .any(|phrase| lower.contains(phrase))
    {
        // A payment or contact reference does not specify participant time.
        return false;
    }
    let words: Vec<_> = lower.split_whitespace().collect();
    words.windows(2).any(|pair| {
        pair[0].ends_with(|character: char| character.is_ascii_digit())
            && matches!(
                pair[1].trim_end_matches([',', '.', ';']),
                "minutes"
                    | "minute"
                    | "hours"
                    | "hour"
                    | "days"
                    | "day"
                    | "weeks"
                    | "week"
                    | "months"
                    | "month"
                    | "visits"
                    | "sessions"
            )
    })
}

fn compact_duration(sentence: &str, previous: &str) -> String {
    if previous.starts_with("A few visits ") {
        if let Some(rest) = sentence.strip_prefix("These visits ") {
            return format!("A few visits {rest}");
        }
    }
    if let Some((subject, end)) = sentence.rsplit_once(" and last ") {
        if let Some((visits, _)) = subject
            .split_once(" consist of ")
            .or_else(|| subject.split_once(" include "))
        {
            return format!("{visits} last {end}");
        }
    }
    let time = sentence
        .split_once(" and include ")
        .map(|(time, _)| time)
        .filter(|time| mentions_duration(time))
        .unwrap_or(sentence);
    time.to_owned()
}

fn exact_minutes(sentence: &str) -> Option<u32> {
    let duration = [
        "The study lasts ",
        "Participation lasts ",
        "The single visit lasts ",
    ]
    .iter()
    .find_map(|prefix| sentence.strip_prefix(prefix))?;
    let (value, unit) = duration.split_once(' ')?;
    let value = value.parse::<u32>().ok().filter(|value| *value > 0)?;
    match unit {
        "minute" | "minutes" => Some(value),
        "hour" | "hours" => value.checked_mul(60),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIEHS: &str = include_str!("../fixtures/niehs_studies.html");
    const NIAAA: &str = include_str!("../fixtures/niaaa_studies.html");

    #[test]
    fn niehs_keeps_open_paid_studies_and_collapses_localized_copies() {
        let records = parse_niehs(NIEHS).unwrap();
        assert_eq!(records.len(), 1);
        let study = &records[0];
        assert_eq!(study.source_id, PEGS_EN);
        assert_eq!(study.url, "https://joinastudy.niehs.nih.gov/studies/pegs");
        assert!(study.eligibility.contains("18+"));
        assert!(study.eligibility.contains("Durham, NC"));
        assert_eq!(study.reward_usd, None);
        assert!(study.reward_note.as_deref().unwrap().contains("provided"));
        assert_eq!(study.duration_min, None);

        let closed = NIEHS.replace(">Open<", ">Closed<");
        assert!(parse_niehs(&closed).unwrap().is_empty());
    }

    #[test]
    fn niaaa_distinguishes_reward_ceiling_from_unknown_amount() {
        let records = parse_niaaa(NIAAA).unwrap();
        assert_eq!(records.len(), 2);
        let visits = &records[0];
        assert_eq!(visits.registry_id.as_deref(), Some("NCT00000001"));
        assert_eq!(visits.reward_usd, Some(5110));
        assert!(visits.reward_note.as_deref().unwrap().contains("up to"));
        assert!(visits
            .duration_note
            .as_deref()
            .unwrap()
            .contains("12 weeks"));
        assert!(visits
            .duration_note
            .as_deref()
            .unwrap()
            .contains("A few visits last about 4–5 hours"));
        assert_eq!(visits.duration_min, None);
        assert_eq!(visits.format, "In person");
        assert!(visits.eligibility.contains("21 years old"));

        let survey = &records[1];
        assert_eq!(survey.reward_usd, None);
        assert!(survey.reward_note.is_some());
        assert_eq!(survey.duration_min, Some(45));
        assert_eq!(survey.format, "Remote");
        assert!(survey.eligibility.contains("Are 18 and older"));
    }

    #[test]
    fn malformed_pages_do_not_report_empty_success() {
        assert!(parse_niehs("<h1>Service unavailable</h1>").is_err());
        assert!(parse_niaaa("<h1>Service unavailable</h1>").is_err());
        assert!(parse_niehs(&NIEHS.replacen("<strong>Compensation</strong>", "", 1)).is_err());
        assert!(parse_niaaa(&NIAAA.replace("id=\"sample-unpaid\"", "id=\"unrelated\"")).is_err());
    }
}
