# Kiln workarounds in Slip (ledger)

Kiln's implementation is frozen until Thursday 2026-12-03. On 2026-11-30 at 08:31 ET the operator ruled:
- A tiny workaround for a Kiln defect may go into Slip, but only if it is recorded here.
- Anything that would mean redesigning an implementation is not worked around. Report it to kiln-helper as critical, with a minimal reproduction.

When Kiln resumes, hand this ledger to kiln-helper. Remove each workaround once the fix is at Slip's pin, and delete its row.

| # | Kiln defect (Kiln WP, if any) | Reproduction | Slip location | How to remove | Added (WP, date) |
|---|---|---|---|---|---|
| 1 | No buffer-kind record. Slip can tell a file from one of Kiln's own buffers (`<built-in>`, `<command line>`, `<stdin>`) only by the name's first byte `<`. Kiln does the same internally (`kiln_source::image_locs::is_predefined`), and `SourceManager::is_virtual` cannot separate the predefines buffer from `<stdin>` or a module's copy of a file. Request: `SourceManager::buffer_kind(FileId)`, set when the buffer is made (no Kiln WP yet). | Any translation unit: the predefines buffer's `file_name` is `<built-in>`, and nothing public but the name says it is not a file. No misclassification is known in Slip's use: every file Slip opens has an absolute name starting with `/`. | `crates/slip_digest/src/owned.rs` `buffer_of`; `crates/slip_digest/src/map.rs` `subject_path` (both from WP-110) | Replace each `starts_with('<')` with the Kiln record (`buffer_kind(file)` is not a file). Gate: `slip_digest`, `slip_cli` `rebuilt`. | PR #69 FR2 (WP-215), 2026-11-30 |
