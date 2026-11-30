# Third-party material in puta-core

No third-party source code or data tables are copied into this crate.

Runtime dependencies (linked via Cargo, not vendored):

| Crate | Licence |
|-------|---------|
| serde, serde_json | MIT OR Apache-2.0 |
| thiserror | MIT OR Apache-2.0 |
| log | MIT OR Apache-2.0 |
| zip | MIT |

`data/page-sizes.json` (compiled in by `page_sizes.rs`) lists dimensions of
public paper/trim standards (ISO 216/269, ANSI, traditional British/Indian
sheet sizes) and application preset sizes as facts; the source of each entry
is recorded in its `source` field. See `docs/research/page-sizes.md` for caveats.

Rows whose `source` is https://print.wiki/data/paper-sizes/ were merged from
the print.wiki "Paper Sizes" chart (Wiki Team, reviewed 2026-11-22) by
`data/merge_print_wiki.py`; `data/sources/print-wiki-paper-sizes.tsv` is the
parsed snapshot (format name, series, mm, in). Only the dimensions, which are
facts, are used; credit to print.wiki.
