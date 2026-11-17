# Research Opportunity Dashboard

A local Rust dashboard that stores research listings in SQLite and builds a searchable HTML page. The live source is the public ClinicalTrials.gov API. Its registry does not have a consistent structured compensation or duration field, so those values show as **Not listed** instead of being guessed. The API query looks for recruiting records mentioning compensation; always check the source page for current details.

## Run

You need Rust and Cargo. From this folder:

```powershell
cargo run -- refresh
```

This requests up to 100 recruiting records from ClinicalTrials.gov, saves them in `output/research.sqlite3`, records the source check, and builds `output/dashboard.html`. Open the HTML file in a browser. Run `cargo run -- build` to rebuild from saved data without fetching.

For the original fictional sample, run `cargo run -- demo`. To add a TSV snapshot, run `cargo run -- import path\to\snapshot.tsv` using the header and columns in `fixtures/sample_board.tsv`. Existing prototype data in `output/opportunities.tsv` is imported into SQLite automatically when the database is first created.

The database has `opportunities` and `source_runs` tables. If a refresh fails, the error is recorded and the saved listings remain available. ClinicalTrials.gov data is public and available at no charge; the source requires attribution and current data. The dashboard identifies ClinicalTrials.gov and shows when each listing was checked. See the [ClinicalTrials.gov data terms](https://clinicaltrials.gov/terms-conditions) and [API documentation](https://clinicaltrials.gov/data-api/api).
