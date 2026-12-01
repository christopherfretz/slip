# KL1 — the lex record: how the preprocessor actually read each byte of a file

A request from Slip to Kiln. Status: **sent** to kiln-helper on 2026-11-30 at 13:1x ET, early, with the operator's go. Kiln WP: pending. kiln-helper's notes call the lex record Kiln WP-3840; this send should be confirmed as that WP. Design 10's K2 (splice and comment-close lexer defects) is Kiln WP-3841. Read at Kiln `fd3b10ed0` (Slip's pin) and Kiln main `76435783a`.

The full text is [design 10](../design/10-insertion-lexical-obligations.md) §7, "Request K1, as text for kiln-helper"; the record it asks for is §2.1 of that design. This file does not restate it. It adds the Slip code the record deletes, the per-opening `inline` keyword sent with it, and the questions that remain open.

Naming: this "K1" is design 10's lex record. It is not WP-191's Kiln K1 (the spec-table operator ADL set, Kiln WP-3789; see [KR16](KR16-operator-rows.md)).

## The Slip need

The operator ruled on 2026-11-30 (09:38 ET) that nothing outside Kiln decides where a token starts or ends, or whether bytes are a comment, a literal, a header name or a directive. Slip still does that in seven places, because no Kiln record says how the preprocessor read a file. A fresh `Lexer` from offset 0 in `LexMode::Normal` reads header names, skipped groups and raw-read lines differently from the preprocessor:

```cpp
#include <a"b.h>   /* x" */
#if __has_include(<a'b.h>)
#endif
#if 0
"unterminated /*
#endif
#error it's
int after;          // a fresh lexer disagrees about every byte above
```

## What is asked

Design 10 §7, items 1 to 4: per selected file instance, the ordered extents of every token the preprocessor took, every comment and every skipped range, each token with a context value (lexer mode, in a directive, in macro arguments), and queries over them. Cost targets: at most 8 bytes per extent kept, no cost for unselected files, under 2% of front-end time with all non-system files selected.

**Sent with it: the per-opening written `inline`.** `NamespaceData::INLINE` is propagated across reopenings, as Kiln's `spec/sema.md` intends ("the extension takes the first definition's inlineness"). Slip needs, per namespace-definition opening, whether the `inline` keyword was written there, and its `Loc`. Details and the reproduction are in [KR19](KR19-small-accessors.md) item 9.

## Slip code it deletes

| Ledger row | Slip location (on `main` unless a branch is named) | What it does today |
|---|---|---|
| 25 | `slip_kiln/src/parse.rs`: `is_token_start` 125, `kinds_around` 153, `kind_of` 168, `expanded_before` 202, `expanded_after` 234, `kind_at` 265, `lex_starts` 277 | re-lexes the file from offset 0 |
| 17 | `slip_kiln/src/ranges.rs`: INTERIM 126-132, `touches_directive` 212-240 | finds directive lines by a `#` scan |
| 28 | `slip_apply/src/compose.rs` about 1500-2260 | the apply scanner |
| 27 | `slip_reduce/src/fold.rs`: `is_only_ws_and_comments` 1964-1996 | "only blanks and comments" by a byte scan |
| 29 | `slip_kiln/src/scan.rs`: `HeaderState` 87-106 | the residue scan's header-name mode |
| 31 | `slip_kiln/src/written_ops.rs`: `arrow_token_after` 3023, `next_token_start` 3033, `fast_token_end` 3290, `fast_ascii_token_len` 3342 | a hand token lexer |
| 38 | `wp/193-fr6` only: `relocate/blocks.rs` `header_text` 1290, `header_has_foreign_tokens` 1386-1410 | reads a namespace header's tokens |
| 37 | `wp/194-fr2` only: `relocate/opening.rs` `opening_writes_inline` 436-447 | reads the `inline` keyword through `lex_starts` |

These are audit §6 rows 8, 12, 13, 14, 24, 31 and 34 (ledger rows above).

## Size and the migration

**M**: a record kept at one point (`lex_raw_from` at `fd3b10ed0`, and where the preprocessor skips), with no new analysis. It does not block the migration on LLVM: every caller above refuses where it cannot classify a token. It does block deleting the interim guard G1 and the apply scanner (design 10, stages B and C).

## Design or implementation

| Part | Kind |
|---|---|
| Semantics of the extents and the context value | Fixed by design 10 §7. |
| Representation, and where it hooks into the preprocessor | **Design (Kiln's).** Design 10 leaves both to Kiln. |
| Question: does the record also cover files Slip scans but does not parse (row 29)? Should Kiln offer a raw-scan entry that owns the header-name mode switch, or should Slip parse those files? | **Design question**, open. |
| Question: is the per-instance hash (item 4) or a per-extent sink cheaper for Kiln? | **Design question**, Kiln's choice. |
| The per-opening `inline` bit and `Loc` | **Implementation** (M; S if the parser already holds the `Loc`). |

## What Slip does until then

Each caller refuses a token it cannot classify, and the interim G1 refuses insertions next to header names and directives. Per design 10 §8, no provisional record may be built in Slip by re-lexing.
