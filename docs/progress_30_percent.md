# Paid Research Opportunity Dashboard: my first 30% check-in

**Project:** CSC461 Rust project  
**Starting point:** `DijeshProposalRust.docx`  
**Date:** October 18, 2026

## Where I am right now

I have the idea pinned down and a small version running. The problem I am trying to solve is simple: paid surveys and research interviews are spread across different websites, and it takes a lot of time to keep checking them. I want a local page where someone can quickly see the reward, time, format, and basic eligibility side by side. For this first checkpoint, I used a made-up sample board. I did that so I could prove the data flow works before dealing with live websites that may change their layout.

I am calling this roughly 30% complete because the requirements, main design, and one end-to-end prototype path are here. It is **not** 30% of the live collection work. The live source adapters, SQLite database, cross-source duplicate matching, and broader testing are still ahead.

## Requirements I wrote down

These are the things the finished project should do:

1. Collect public research opportunity listings from three to five sources. I will start with one source and add the next only after its full path works. The original proposal mentions User Interviews, Respondent, and a university research board as candidates; I still need to check what each site actually makes public and allows me to collect.
2. Put every listing into one common shape: source, source ID or URL, title, reward, estimated time, format, eligibility, link, first seen time, and last checked time. A missing reward or time should be shown as unknown instead of guessed.
3. Save listings locally so I can tell what is new, what has changed, and what I have already seen. A source failure should not erase older good data.
4. Find exact repeats from the same source first. Later, I want a careful cross-source duplicate check based on normalized title, reward, time, and link, with a way to inspect uncertain matches.
5. Show the saved listings in a local dashboard. The user should be able to search, filter, and sort them, and open the original source page.
6. Show when a source was last checked and report collection or parsing errors clearly, including missing fields or changed page structure.
7. Provide setup instructions, tests for the parsers and change detection, and a short demonstration.

My quality requirements are that the app should work locally, keep the source link visible, escape untrusted text before putting it in HTML, and avoid silently inventing data. It should use only publicly accessible pages. I will check each source's access rules and keep requests polite when live collection is added.

## What I learned from the analysis

The main difficulty is the input, not the table on the screen. Different sites call payment and duration different things. Some show a range, some hide eligibility in longer text, and some may render the page with JavaScript. This means I need one parser per source, followed by validation into a shared record. I cannot honestly promise that every source will have the same fields.

There are two kinds of duplicates. The easy kind is the same source ID appearing again on the next check. The harder kind is one study posted on two websites with slightly different wording. I have implemented the first kind in the prototype. I am leaving fuzzy matching until I have real examples, because merging two different studies would be worse than showing a duplicate.

The other issue is trust. A listing can disappear or change after I save it. That is why I keep the original link and the last checked time. The dashboard is for finding and comparing possibilities; someone still needs to confirm details on the source page before applying.

## Design I am aiming for

The planned flow is:

`public source page -> source-specific collector/parser -> common record + validation -> SQLite -> local dashboard`

Each source adapter will return records in the same format and an explicit success or error result. The app will save a successful check as one batch, update records with the same source ID, and keep old records if a source check fails. I plan to use Rust with `reqwest` for HTTP, `scraper` for HTML parsing, and `rusqlite` for SQLite, as proposed. Those crates are not part of this offline first slice yet.

For SQLite, I expect one `opportunities` table with a unique `(source, source_id)` pair and columns for the shared fields, first seen, and last checked. I also expect a `source_runs` table for check time, outcome, and error message. I may add a separate `opportunity_changes` table if I want a visible history instead of only the latest values. The dashboard should read from that store and show new, updated, and last checked information.

I want the dashboard to start with a compact list and a few useful controls: search, format filter, highest reward, shortest time, and title order. The current page already tries out that layout. I kept the source next to each title so the user knows where the entry came from.

## The small prototype I made

The prototype is a Rust command-line program with no external crates. It reads `fixtures/sample_board.tsv`, checks the rows, saves them in `output/opportunities.tsv`, and creates `output/dashboard.html`. The sample has four fictional opportunities and `example.org` placeholder links. It is clearly labeled as sample data in the dashboard.

On import, the program checks the header, required fields, positive whole-number reward and duration, allowed formats, HTTP links, and repeated IDs in the same snapshot. It validates the whole snapshot before changing the saved file. Then it matches rows by source and source ID. It reports how many are new, changed, or unchanged, and remembers when each listing was first seen and last checked. The generated HTML escapes listing text. In the browser, I can search, filter by format, and sort by reward, time, or title.

To try it, I run `cargo run --offline -- demo` from the project folder, then open `output/dashboard.html`. Running the same command again should report four unchanged listings. I can edit a copy of the sample file and run `cargo run --offline -- import path\to\copy.tsv` to see a changed listing. `cargo test --offline` checks the merge behavior, duplicate rejection, and HTML escaping.

I deliberately used TSV for this checkpoint because the needed crates were not available offline in this workspace. It is a temporary format with a clear limit: fields cannot contain tabs or line breaks. The prototype also does not yet fetch websites, handle missing fields as unknown, mark listings inactive when they disappear, or detect duplicates across sources. Those are planned features, not completed ones.

## What I checked

I compiled and ran the Rust tests. All three pass. I also ran the sample import and checked the new, unchanged, and changed counts, plus the generated page. The results are reproducible with the commands in `README.md`.

## What I will do next

My next step is to replace the sample import path with one real, permitted public source. I will save a few HTML examples and write tests around its parser, especially for missing or changed fields. After that I will move storage to SQLite and add source-run error reporting. Then I can add more sources, make the dashboard read the real data, and evaluate duplicate handling against examples I check by hand.

For evaluation, I will compare a small sample of dashboard entries with the original pages and record where the parser gets payment, time, format, or eligibility wrong. That should give me a real measure of how useful the app is, instead of only showing that the code runs.
