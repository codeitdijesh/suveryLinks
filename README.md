# Research Opportunity Dashboard

A local Rust application that scrapes study listings from two public HTML pages, NIH/NIEHS and NIH/NIAAA. It uses `scraper` to parse the pages, SQLite to store listings and refresh history, and a local HTML dashboard to search and compare studies. [Project repository](https://github.com/codeitdijesh/suveryLinks)

## Run the dashboard

Use Rust and Cargo with your platform's C build tools for bundled SQLite. The first Cargo build downloads the locked dependencies. Run these commands from the repository root.

```powershell
cargo run --locked -- refresh
```

Open `output/dashboard.html` in a browser. Refresh checks both sources and updates the dashboard and the SQLite database at `output/research.sqlite3`. Git ignores the generated `output/` directory, so open it from the local project folder. The HTML works locally after generation.

```powershell
cargo run --locked -- build
cargo run --locked -- demo
cargo run --locked -- import path/to/snapshot.tsv
cargo test --locked
```

- `build` regenerates the page from saved data.
- `demo` imports four fictional listings labeled **Demo sample (fictional)**.
- `import` accepts the eight tab-separated columns in [the sample TSV](fixtures/sample_board.tsv). Source, source ID, title, and HTTP(S) URL are required. Leave unknown reward, duration, format, or eligibility blank. Rewards use whole USD amounts, and times use whole minutes. Supported formats are Remote, In person, and Hybrid.
- The first database upgrade preserves existing SQLite rows. If SQLite is empty, it also imports the old `output/opportunities.tsv` with its saved timestamps.

## Query SQLite locally

From the project folder, use the SQLite shell built into Python 3.12 or newer. Run the first command to list the two tables or the second to count active listings by source.

```powershell
python -m sqlite3 output/research.sqlite3 "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'"
python -m sqlite3 output/research.sqlite3 "SELECT source, COUNT(*) AS listings FROM opportunities WHERE active = 1 GROUP BY source"
```

Use `python -m sqlite3 output/research.sqlite3` for an interactive shell and `.quit` to exit. The `opportunities` table holds listings and the `source_runs` table logs refresh attempts. Older databases retain former ClinicalTrials.gov rows as inactive history. The dashboard displays the current sources and any imported snapshots or demo data.

## Sources

| Source | What the dashboard collects |
| --- | --- |
| NIH/NIEHS | Study cards marked open and compensated. Includes the source's age, sex, and location criteria. The listing gives a compensation indicator. [Study directory](https://joinastudy.niehs.nih.gov/studies) · [Crawler rules](https://joinastudy.niehs.nih.gov/robots.txt) |
| NIH/NIAAA | Public recruitment entries that advertise compensation. Includes published payment conditions, visit information, eligibility, and a registry ID when available. [Recruitment page](https://www.niaaa.nih.gov/join-study) · [Crawler rules](https://www.niaaa.nih.gov/robots.txt) |

The NIH collectors request public recruitment pages and link back to the published listings. NIH provides guidance on reusing content and linking to its sites. [NIH reuse guidance](https://www.nih.gov/about-nih/frequently-asked-questions)

## How refresh works

- Each source is validated and saved independently. A successful check records new, changed, and unchanged entries. Listings omitted from a complete result become inactive and remain available in the dashboard. A listing that returns becomes active again.
- A failed check is recorded with its error. Saved listings for that source remain available, and the other sources continue refreshing. The CLI exits with an error after rebuilding the dashboard if any source failed.
- SQLite keeps each source's identity, first-seen time, latest check, and latest change time. The dashboard groups listings with the same NCT ID or normalized listing URL and displays the related original links.
- Missing fields show as **Not listed** or **See source**. Numeric compensation filters and sorting use the amount published by the source, including ceilings labeled **up to**. Visit ranges and multi-visit schedules are shown as text.

## Short demonstration

1. Run `cargo run --locked -- demo`, open `output/dashboard.html`, and choose **Demo sample (fictional)** in the Source filter. Search for **student** and open the eligibility details.
2. Clear the search and sort by **Highest reward**. The $75 transit interview appears first. Run the demo a second time to see four unchanged listings in the terminal.
3. Run `cargo run --locked -- refresh` and reopen the HTML file. Expand **Source status** to see the latest attempts and result counts. Try **New** or **Inactive** in the listing status filter, then open a live source link.

## Sample checks

- **NIH/NIEHS** lists PEGS as open, compensated, and available to adults. Its detail page describes payment based on surveys and samples without giving a single amount. [Original PEGS listing](https://joinastudy.niehs.nih.gov/studies/pegs)
- **NIH/NIAAA** lists the ZIP8 study as in person in Bethesda, with sessions of 4–10 hours and possible compensation up to $660. The dashboard retains the range and the payment ceiling. [Original ZIP8 listing](https://www.niaaa.nih.gov/join-study#role-ion-transporter)

Automated tests use saved source excerpts and in-memory databases to check both collectors, migration, listing status, failure retention, duplicate grouping, and safe rendering.
