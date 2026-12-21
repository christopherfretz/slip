# Site-ladder closure evidence: LLVM `support` target

Extracts from the per-pass checkpoints (`rounds/site-ladders-*.json`) of
`cargo xtask corpus target run support --site-ladders --judge-rounds 40`,
on an x86_64 host, for readers who have no corpus. LLVM 19.1.7; paths are
relative to the corpus source root.

| file | Slip | Kiln | passes |
|---|---|---|---|
| `slip-d2da211b3.json` | d2da211b3543 | 107764d22 | 2-11 (stopped after pass 11) |
| `slip-1e5d163221c9.json` | 1e5d163221c9 | 107764d22 | 1-3 (more as its passes arrive) |

## Layout

- `passes.<n>`: the checkpoint written after pass n.
  - `isolation`: `blame[-1].isolation` as the checkpoint has it. The rounds
    are converted to pass numbers (`bundle_round_pass`, `control_round_pass`)
    and the control overlay digest is dropped. `active` and `cause` are not
    fields of this head's checkpoint, so they do not appear.
    `added_evidence` and `not_caused` readers are shortened to 12 hex digits.
  - `pin_schedule`: as written.
  - `judge_rounds_used` (of 40), `pins`, `pending_pins`, and
    `context_missing` (the count of `blame[-1].context_missing`).
  - `rejected_readers`: each reader refuted in `blame[-1]`, with its
    refutation count and first diagnostic. The first diagnostic is the one
    marked `first`, else the first in table order, with blame and caret
    location. Each reader is named by its translation unit (`tu`), read from
    the run's plan, which records each reader's digest just before its
    compile command. Only if a digest is not found there, `tu_inferred`
    holds the most-cited source file among its diagnostics' sites (an
    inference, not a record).
- `elements`: every element whose state differs across the passes in the
  file, or that is born after the first of them, or whose record names
  ErrorTest, Path.cpp or Error.h. For each: id, kind, state by pass, text,
  origin, helped/harmed with readers, requester count, birth context, and
  why it is listed.
