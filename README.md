# Paid Research Opportunity Dashboard — early prototype

This is the first working slice of the project described in `DijeshProposalRust.docx`. It imports a **synthetic sample** of research listings, keeps a local record, and builds a dashboard that opens in a browser. It does not yet collect live websites.

## Run

You need Rust and Cargo. From this folder:

```powershell
cargo run --offline -- demo
```

Open `output/dashboard.html` in a browser. Search, filter by format, or change the sort order. The saved records are in `output/opportunities.tsv`.

To import another tab-separated snapshot with the same columns:

```powershell
cargo run --offline -- import path\to\snapshot.tsv
```

Run the same import again to see unchanged listings. Edit a reward or title in a copy of the snapshot and import that copy to see an update. The importer rejects missing fields, duplicate source IDs within a snapshot, invalid numeric values, and non-HTTP links. The whole snapshot is checked before saved data is changed.

To rebuild the page from saved data:

```powershell
cargo run --offline -- build
```

`cargo test --offline` runs the small tests. The current format is intentionally simple TSV, so field values cannot contain tabs or line breaks. The future version will use SQLite and source-specific parsers.

The requirements, analysis, design, and progress record are in [docs/progress_30_percent.md](docs/progress_30_percent.md). A [Word version](docs/Progress_30_Percent.docx) is also provided.
