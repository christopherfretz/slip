# KR15 — include-family directives inside skipped groups: what remains after Kiln WP-3728

A request from Slip to Kiln. Status: **for Thursday 2026-12-03**, not sent. It follows up Kiln WP-3728 (#968, "pp/record: record inclusion directives in skipped conditional groups"), which is at Kiln `fba458ceb` (PR #61's pin) and not at `fd3b10ed0` (Slip's pin). Kiln's `spec/pp.md` describes it under "Skipped inclusions". Kiln WP-3828 (#1013, computed inclusion and `#embed` rows carry their operand macro reads) is on Kiln main `76435783a`.

`spec/verify.md` cites "Kiln WP-3728" for two things: narrowing W1 and rule (2) to skipped groups that hold an inclusion, and the "token-level content check" of limit (iii). WP-3728's rows provide both once PR #61 merges. This file asks for what they do not cover.

## The Slip need

The operator's migration moves code that read-only dependencies include and that is built under other flags. A skipped group in a file Slip owns or reads may be taken in the dependency's build. What matters is whether the group holds a directive that would bring in a file, and which file:

```cpp
// ro/config.h (read-only; built by its owner with -DRO_FEATURE)
#ifdef RO_FEATURE
#include "legacy/feature.h"      // which file is this, in that build?
#include_next <legacy/x.h>       // depends on where config.h was found
#include FEATURE_HDR             // a computed name, not expanded
import <legacy/unit.h>;          // a header-unit import: no row today
#endif
```

WP-3728 gives a row for each of the first three lines (kind, `#`, operand span, spelled text, operand kind, `cond()`, `parent()`), with no header lookup, no macro expansion and no evaluation. It gives no row for the `import` line, and it does not say where the rows fall relative to the rows of the other `PpRecord` tables.

## What is asked

1. **Question: resolving a skipped inclusion's spelled header name.** For a `HeaderName` row, the file the same directive would find if it were live at that point, under the unit's own search paths. Is this well-defined for Kiln? `#include_next` depends on the directory the current file was found in, which is known. A quoted include depends on the includer's directory, which is also known. Does anything else that a skipped group cannot change enter the search? If it is well-defined, a lookup-only query, not a stored column, is enough: `resolve_skipped_inclusion(i) -> Option<FileEntry>`, made on demand. Slip does not ask for expansion of `Macro` operands.
2. **Rows for header-unit `import <h>;` and `import "h";` inside a skipped group**, in the same table, with a new kind. Today `spec/pp.md` says a header-unit import in a skipped group has no row.
3. **A sequence stamp shared across `PpRecord` tables:** one `u32` per row of the inclusion, skipped-inclusion, conditional, definition and undefinition tables, from one counter in the order the preprocessor met them. Slip rebuilds this order today. Cost target: 4 bytes per row, only when the record is on.

## Slip code it deletes

| Ledger row | Slip location (on `main`) | With |
|---|---|---|
| 14 | `slip_digest/src/owned.rs`: `check_tainted_skipped_groups` 1283, `check_read_only_skipped_groups` 1336 | WP-3728 (PR #61); item 1 narrows them further |
| 15 | `slip_digest/src/owned.rs`: `maybe_record_cmdline_skipped` 1445-1484 | WP-3728 and WP-3828; item 1 |
| 16 | `slip_kiln/src/inclusions.rs`: `place_items` 604, `build_stream` 705, `rest_unordered` 826, `directive_in_invocation_with_cond` 841; `reads_earlier_self` 64, `skipped_by_own_macro` 224, `skipped_conds` about 455-545 | item 3 |

These are audit §6 rows 9 and 10.

## Size and the migration

Item 1 is **M** if well-defined (a search Kiln already does, run on demand). Item 2 is **S**. Item 3 is **M** (one counter, a column per table). None blocks the namespace move on LLVM. On the operator's migration, item 1 decides whether limit (iii) can be narrowed from "count and note" to "refuse only groups that bring in an owned or moved file".

## Design or implementation

| Part | Kind |
|---|---|
| 1 Resolving a skipped header name | **Design question**: is it well-defined, and which state does it read? |
| 2 Skipped header-unit imports | **Implementation**, plus a **design question**: does recognizing an import line in a skipped group need the import-sequence state a live line uses? |
| 3 Sequence stamp | **Implementation**. **Question:** would Kiln rather give one merged event stream than a stamp per table? |

## What Slip does until then

W1 and rule (2) refuse every tainted or read-only skipped group that might matter (interim over-refusals `skipped-t01` and `skipped-t02`, `spec/verify.md` §9.2). Limit (iii) counts and notes command-line hits without refusing (`verify.ownership.cmdline_skipped_groups`). Header units stay safe only through `UnitInfo/imports`. Ledger rows 14, 15 and 16.
