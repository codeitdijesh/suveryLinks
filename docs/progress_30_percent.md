# Paid Research Opportunity Dashboard: 30% Progress Report

**CSC461 Rust Project | October 18, 2026**

## Goal and requirements

Paid surveys and research interviews are scattered across different sites. My goal is a local dashboard that compares each opportunity's reward, estimated time, format, eligibility, and original link. The finished project should collect public listings from three to five permitted sources, save them locally, identify new or changed listings, and let users search, filter, and sort. It must report collection errors and keep older data when a source check fails. I will confirm each site's access rules before collecting live data.

## Analysis and design

Sites describe rewards and study details differently, so each source will need its own parser and validation before its listings become common records. A missing value should appear as unknown rather than be guessed. Matching a repeated source ID is straightforward; detecting the same study across different sites will need real examples and careful review. I plan to use Rust with source-specific collectors, `reqwest` and `scraper` for public pages, `rusqlite` for storage, and a local HTML dashboard. The database design includes an `opportunities` table keyed by source and source ID, plus a `source_runs` table for check times and errors.

## Work completed and checked

I built an offline Rust prototype using four fictional listings in a TSV sample. It validates the entire snapshot before saving, rejects missing fields and duplicate IDs, tracks new, changed, and unchanged records, and preserves first-seen and last-checked times. It generates a local dashboard with search, format filtering, and sorting by reward, time, or title. Listing text is escaped before it appears in HTML. I ran `cargo test --offline`; all three tests passed. I also imported the sample twice to check that the second import reports unchanged listings.

## Current limits and next steps

This is about 30% complete because the requirements, design, and one complete sample-data path are working. It does not collect live websites yet. The TSV format cannot hold tabs or line breaks, and the prototype does not yet support missing values, SQLite, source error history, inactive listings, or cross-source duplicate detection. Next I will choose one permitted public source, save example pages, add parser tests, and connect its records to SQLite. I will then add source-run reporting and compare dashboard entries against their original pages before expanding to more sources.
