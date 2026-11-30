# WP-174 redesign: insertions are proved on Kiln's own reading, in the verify job

(Fable, 2026-11-30. Answers `.build/design-174/brief.md`. Read against
`wp/174-fr13` at `0cf1b1614`, Kiln pin `fd3b10ed0`, clang 19.1.7 in `.corpus`.)

## 0. The decision in one page

**The cause of the 13 rounds.** `slip apply` has no front end, no dialect and
no macro table, and it was asked to prove a fact about how a preprocessor
reads bytes. So it grew a second lexer (`compose.rs`, about 1,500 lines:
`scan`, `Reading`, `directive_paths`, `header_name_end`, the state set and
its bound) that has to agree with clang in every lexer state, in every
dialect, without knowing which one applies. Each review found one more
state. That cannot converge: the lexer's mode depends on preprocessor
context (macro contents, `import` sequences, `__has_include` reached
through a macro), and apply cannot have that context.

There is a second, quieter instance of the same class. `slip_kiln`'s
`Tokens::lex_starts` / `is_token_start` (`crates/slip_kiln/src/parse.rs`)
re-lex a file from byte 0 in `LexMode::Normal`. That is also an emulation
of what Kiln's preprocessor did, not a record of it (no header-name mode,
no skipped groups, no raw lines). Any design that "asks Kiln" through that
door inherits the bug class.

**The design.** One reader decides how bytes lex: Kiln's preprocessor, in
each observer, while it actually preprocesses the translation unit.

1. **Kiln keeps a lex record on request** (new, Kiln request K1): for
   selected files, the extents its file lexer really produced during this
   parse (tokens, comments, skipped ranges), each token with the context
   it was lexed in (mode, in a directive, in macro arguments).
2. **Map side (producer).** An insertion claim is bound from the pre-image
   lex record: both neighbouring tokens and their contexts are recorded in
   the claim ("site facts"). A site the record does not show as a token
   boundary in plain code is not claimed.
3. **Apply stops lexing.** It composes bytes and lays out lines as today,
   and records, per inserted text, a **lexical obligation** in the overlay:
   the post-image range, and what the token on each side must be.
4. **Verify job (trusted base).** The job already re-parses the post-image
   in every affected observer. It now asks Kiln for the lex record of the
   overlay files and checks each obligation against it: the inserted bytes
   are whole tokens of their own in plain code, and the tokens on both
   sides are where and what they were. Per observer the answer is `holds`,
   `fails` or `not seen`; over the run the rule is that of spelled
   obligations (`spec/verify.md` §10.3): one failure fails the run, and
   "seen by nobody" fails the run.
5. **A lexical frame digest** (second stage, same record): per observer and
   owned file instance, a hash of the whole lex record; verify shows that
   outside the edits the post-image's record equals the pre-image's. This
   is "every other byte as it read it before", exactly, for replacements
   as well as insertions.

This is option (a) done in the only place where it is free (the verify job
has the real parse, the real dialect and the real macros of each observer),
fed by option (b) (facts recorded from Kiln's stream at map time). Option
(c) falls out as a rule of the check (plain code only). Option (d)'s oracle
is kept, but as a test tier, not as product logic.

**What "closed by construction" means here, and what it does not.**
- Closed: *no Slip component other than Kiln's preprocessor decides how
  bytes lex.* There is no second reader left to disagree. Dialects, macros,
  `#if` branches, header names from any cause, raw lines, import sequences,
  splices and trigraphs are whatever Kiln did in that observer. A new lexer
  state in Kiln needs no change in Slip.
- Not closed, and not closable inside WP-174: *Kiln and clang reading the
  same bytes differently.* That is the "one front end" limit already
  stated in `spec/verify.md` §8, and it sits under every Slip verdict, not
  only insertions: a replace edit on a token that Kiln sees and clang reads
  as comment text is the same wrong answer today, and nothing scans for it.
  It is handled where it belongs: a Kiln/clang **lexical differential**
  (package L7) run over the corpus and over every probe of reviews b to n,
  Kiln defects with reproductions (request K2), and a small, shrinking,
  byte-level guard for the divergences known today (§5).

The coordinator should say this boundary to the operator in these words.
After the redesign a review of insertions has two questions only: does
verify's check read the record correctly (about 200 lines, trusted base),
and does Kiln's lexer match clang's (a Kiln conformance question, with one
lexer under test instead of two).

## 1. Question 1: the four options

| | (a) re-lex the image with Kiln, compare streams | (b) record the boundary and context at map time, apply checks bytes | (c) restrict where insertions land | (d) keep the scanner, add an oracle |
|---|---|---|---|---|
| Exact or conservative | Exact per observer **only if** the lex is the preprocessor's own (it needs macros, the include stack, `#if` outcomes). A stand-alone re-lex in apply is another emulation | Exact for the pre-image. Says nothing sound about the post-image by itself: "self-delimiting in the recorded context" is again a lexer rule in apply (splices, `\` at the end of the text, a `#` put at a line start, text that opens a comment) | Conservative. It shrinks the states but still needs someone to attest the context, and wraps go around `#include` lines and inside namespaces, not only after top-level declarations | Conservative at best. The scanner still grows; the oracle only turns its misses into refusals, if the oracle itself is the real reading |
| Cost per file | In apply: a full preprocess per observer per file, which apply cannot do. In verify: zero extra parse (the job parses anyway) | Map: O(1) per claim. Apply: O(text) | As (b) | Scanner (7.9 to 9.1 ms median per file, debug; round 13 is 10 to 26% slower than round 12) plus the oracle |
| Memory at 10^7 lines | In verify: the record of the overlay files one observer reads, at most 8 bytes per token, dropped with the unit | 2 token ranges and 2 bytes per claim | As (b) | Scanner state plus the oracle's |
| Needs from Kiln | The lex record (K1) | The lex record at map time (K1) | An attestation, which is K1 again | The oracle is (a) |
| Macros | The record marks tokens lexed in macro arguments; exact | Exact at map time | Excluded by rule | Unknown to the scanner (WA-l1, WA-n1's macro form) |
| `#if` branches per observer | Per observer: a skipped range is in the record | Per claiming observer only; another observer's reading of the same bytes is not covered | Same gap as (b) | Scanner reads every branch as tokens |
| Files no observer reads | Cannot hold: "seen by nobody" fails | Cannot be claimed | Same | Scanner accepts on its own word |

**Chosen: (a) in the verify job, with (b) as its producer side, on one Kiln
lex record.** Reasons:

1. It is the only place with the information. The mode of clang's (and
   Kiln's) lexer at a byte is a function of the whole translation unit up
   to that byte. The verify job is where Slip has that, for every
   observer, already paid for.
2. It is what the specs already say. `spec/edits.md` opens with "Nothing in
   this file is trusted … what catches them is verification", and WP-174's
   own *Trusted base* section says apply is not trusted base. The spelled
   obligation of `spec/verify.md` §10 is the precedent: apply records a
   post-image range and what must be true there; the trusted base checks
   it in each observer; `unseen` fails. The lexical obligation is the same
   mechanism one level down (tokens instead of referents).
3. Nothing is written to the tree before a result permits it (`spec/edits.md`
   §1 rule 7), so a failure in verify is as early, for the user's files,
   as a refusal in apply. Both fail the whole set today.
4. The over-refusals of the scanner go away (OR-m1, SF-n1's bound edge, the
   15 corpus sites), because nothing is read "under every reading" any
   more: each observer has one reading.
5. (b) alone is not enough because the post-image is new bytes: apply's
   layout (own line, indentation, closing splices) and other edits and
   copies around the site decide how the inserted text lexes. Only a read
   of the post-image shows it. (b) is kept for two things: early, precise
   refusal at the claimant ("this site is inside a directive"), and the
   expected neighbours the post-image check compares against.

## 2. The design in detail

### 2.1 The lex record (Kiln, request K1; Slip door `slip_kiln::lexrec`)

Kept on request, like the preprocessing record, for a set of files the
caller selects (by `FileId` predicate, decided when a file is entered).
Per **file instance** (one entry of a file; a file included twice has two):

- **Extents**, in file order, each `[lo, hi)` in bytes of the file as
  loaded, of exactly what the preprocessor's file lexer consumed in this
  parse:
  - `token`: one preprocessing token as the preprocessor finally consumed
    it (after any push-back and re-lex, for example `<` re-read as a header
    name). With its **context**:
    - `mode`: the lexer mode it was lexed in (normal, header name,
      raw rest-of-line, and any other mode Kiln has);
    - `in_directive`: the token is part of a preprocessing directive (its
      `#` included), or of an `import`/`module` directive line Kiln handles
      in the preprocessor;
    - `in_macro_args`: lexed while collecting the arguments of a
      function-like macro invocation (from its `(` through its `)`).
  - `comment`: one comment.
  - `skipped`: a range the preprocessor did not lex as tokens (a
    conditional group not taken, the rest of a file after `#pragma once`
    or an early exit, a raw-read line body if Kiln reads it without
    tokens).
- Everything between extents is white space **as Kiln's lexer skipped it**
  (splices included). Extents are disjoint.
- **Queries**: the extent containing or following an offset; the last
  token extent ending at or before an offset; iteration over a byte range.
- **Frame digest** (for §2.6): per instance, on request for a (larger) set
  of files without keeping extents: a 128-bit sum, over every extent, of a
  keyed hash of `(lo, hi, extent kind, context)`. Either Kiln computes it,
  or Kiln calls a sink per extent and Slip sums; Kiln chooses.

Slip treats `context` as opaque except for one predicate, **plain**:
`mode = normal`, not `in_directive`, not `in_macro_args`. Slip never
interprets a token kind. So a new Kiln lexer mode is a new context value
that is "not plain" and compares unequal; no Slip change.

Required property (the one thing the trusted check relies on; Kiln states
and tests it): *the record is written at the single point where the
preprocessor takes a token from a file lexer* (`lex_raw_from` at this pin,
and whatever path skips groups), so it is the reading, not a second lex.

Cost targets: at most 8 bytes per extent kept; nothing for unselected
files; under 2% of parse time with every owned file selected.

`Tokens::lex_starts`, `is_token_start`, `kinds_around` and `kind_at` move
onto the record (package L3), which removes the emulation named in §0 for
their existing callers too.

### 2.2 Site facts in the claim (map side)

A producer asks `slip_kiln` for a site: `(file, at, side)` → facts or a
refusal. From the pre-image record of the instance the producer is in:

- `prev`: the last token extent ending at or before `at`; `next`: the
  first token extent starting at or after `at`. Either is absent at a file
  end. The bound token (`InsertClaim.token`, unchanged) is `prev` for
  `after` and `next` for `before`.
- The site is **claimable** when no token, comment or skipped extent
  contains `at` in its interior, and the bytes between `prev` and `next`
  hold no skipped extent. (Comments in the gap are fine. A `>` inside a
  lexer `>>` is the interior of a token: round 8's rule (A) is now just
  this.)
- Otherwise the producer makes no insertion there (a `refuse` claim with
  reason `directive`, or a new reason `not_a_boundary`; package L4 picks).

```
InsertSite := prev: opt<Tok>      absent at the file's start
              next: opt<Tok>      absent at the file's end
Tok        := lo: uv, hi: uv      the token's range in the pre-image file
              ctx: uv             Kiln's context value at the plan's Kiln pin (opaque; 0 = plain)
```

Carried beside the claims in a **new optional section** (shards:
`insert_sites`, parallel to `insertions.claims`; edit sets: the same beside
`InsertEdit`), so every existing shard and edit set reads unchanged
(`spec/model.md` §2). Reduce: two `insert` claims equal in today's identity
whose site facts differ are **divergent** (the observers read the site
differently; nothing is guessed). A claim without facts (hand-written
shards, old tests) is valid and means "no expectation": the check then
requires plain neighbours (§2.4 step 4), which is the conservative reading.

The gap rule of today's §4.2 ("white space only between `at` and the bound
token, no directive around `at`") is no longer checked by lexing bytes
anywhere. For a Kiln producer it holds by how the facts are made; for any
producer it is proved on the post-image.

### 2.3 Apply

Apply keeps everything that is about bytes and order, and loses everything
that is about tokens.

**Kept unchanged:** `Compose::expand`, travel with copies, `(side, rank)`
order, `Mark`s, `merge_runs` and the source-gap order rule, `settle` and
the *Lines* rules (indentation, line endings, `splice_open` /
`close_splices`), `POST_MAX`, spelled obligations (Decision 7), spans, the
patch, the journal, the writer. `splice_open` and the line rules stay as
layout heuristics; a layout that turns out wrong (a run spliced into a
comment, text that becomes a directive) now fails an obligation instead of
being a wrong answer.

**Kept, byte-level, no lexing:** `at` not between the `\r` and `\n` of a
CRLF; the clamp rule reduced to "the bytes between the offset and the
copy's edge are spaces and tabs" (the "outside comments and literals" half
is dropped: a clamp inside a comment lands the run in the comment, which
the obligation reports); the divergence guard of §5.

**Removed (at stage C, §6):** `scan`, `Reading` and its tables, `Lexed`,
`Spans`, `Near`, `directive_paths`, `raw_line_end`, `header_name_end`,
`element_end`, `spaceship_then_equals`, `kiln_split`, `check_gaps`,
`check_directives`, `check_blind`, `check_contexts`, `check_level`,
`starts_directive`, the live bound and ceiling. About 1,500 lines of
`compose.rs` and most of `spec/edits.md` §4.2's map-side paragraph and
§7.1 *Context*.

**Added:** one **lexical obligation** per inserted text, at every place it
lands (root and each copy), recorded from the `Mark::Item` ranges after
`settle`:

```
LexObligation := file: uv           index into the overlay's files
                 lo:   uv
                 hi:   uv            lo < hi <= post size: the insertion's own text, without the
                                     indentation and line endings apply wrote around it
                 site: uv            index of the InsertEdit (for the report)
                 prev: opt<Expect>
                 next: opt<Expect>
Expect        := edge: uv            post-image offset where the previous token must end
                                     (prev) or the next token must start (next)
                 ctx:  uv            its context, from the claim's site facts
```

`prev`/`next` are set only when apply can state them without reading
tokens: the item is the first (last) of its run, the claim has site facts,
and the neighbouring token's bytes are original bytes of the same file
reached in the same text as the run (the file's own text, or the same
copy), so that its post offset is its pre offset moved by the layout.
Otherwise the side is absent (a neighbour that another edit replaced, a
run clamped at a copy's edge, an inner item of a run, a claim without
facts). Absent is always safe: the check then demands a plain neighbour.

The overlay gains an optional section `lex` (sorted by `(file, lo, hi)`),
absent when the set has no insertion, so existing overlays are unchanged.

### 2.4 The check (verify job, trusted base)

In the parse of `spec/verify.md` §5.2 step 1, the job selects the overlay
files that carry lexical obligations for the lex record. For each
obligation `O` and each instance `I` of its file in this observer:

1. **Not seen** in `I` if one comment extent or one skipped extent contains
   `[lo, hi)`. (The observer reads none of it as code; its program is
   unchanged.)
2. **Fails**, `cut`: an extent (token, comment or skipped) contains `lo` or
   `hi` in its interior. (The text joined a neighbour, sits inside a
   literal or a header name, or opened something that runs past its end,
   or closed a comment or a group that began before it.)
3. **Fails**, `not_plain`: a token extent inside `[lo, hi)` is not plain
   (the text is being read as part of a directive, as macro arguments, or
   in a non-normal mode). **Fails**, `empty`: no token and no comment
   extent lies inside `[lo, hi)`.
4. **Neighbours.** Let `p` be the last token extent ending at or before
   `lo`, and `n` the first token extent starting at or after `hi`.
   - `O.prev = (edge, ctx)`: fails, `neighbour`, unless `p` exists,
     `p.hi = edge` and `p.ctx = ctx`. `O.prev` absent: fails unless `p` is
     absent or plain.
   - `O.next` likewise with `n.lo`.
   - No skipped extent lies between `p` and `n`.
5. Otherwise it **holds** in `I`.

In the observer: `fails` if it fails in any instance; else `holds` if it
holds in any; else `not seen` (also when the file was not entered).
Over the run, as `spec/verify.md` §10.3: failed in some observer → failed
(with kind, first observer in plan order, place); holds somewhere and
fails nowhere → passed; else failed, `unseen`. A run with a failed lexical
obligation is not verified. A new shard section of phase `verify`
(`lexical`, shaped like section 26 `spellings`) carries seen, held and
failed; conclude and the report gain the matching fields.

**Why this is the brief's property.** Kiln's file lexer is deterministic:
the next token from a boundary is a function of the bytes ahead, the lex
options, the mode and the directive state. For an observer where `O`
holds:
- the bytes before `lo` are the pre-image's; the last token before `lo`
  ends where it ended (step 4) and nothing crosses `lo` (step 2), so the
  prefix reads as before;
- the inserted bytes are whole tokens lexed as plain code (steps 2, 3): not
  swallowed, not joined, not a directive, not macro arguments;
- the next token starts where it started, in the context it had (step 4),
  and the bytes after are the pre-image's, so the lexer goes on from the
  same boundary in the same mode over the same bytes.

What can still differ further on is not lexer state but **preprocessor or
parser context that the inserted tokens legitimately change** (an inserted
`namespace x {` changes the brace depth that clang's and Kiln's import
sequence looks at; an inserted `#define` changes macros). Those are effects
of what the insertion means. The semantic digest judges them today, and
§2.6 makes them a lexical finding as well.

The three wrong answers of the brief map to: swallowed → step 1 (`not
seen`; `unseen` over the run fails) or step 2; changes how neighbouring
bytes lex → step 4 (and §2.6 beyond the neighbours); joins a neighbour →
step 2.

### 2.5 Macros, `#if` branches, unread files

- **Macros.** A claim is tier 0. In the claimant its neighbours' contexts
  are recorded, including "in macro arguments" for a neighbour that is the
  `)` of an invocation. In any observer where the inserted text is itself
  lexed as macro arguments, step 3 fails it (conservative: an argument can
  be dropped or duplicated by the macro, so "tokens of its own" cannot be
  said). A `<` read as a header name because of a macro
  (`#define HI __has_include`, `#define IMP import`) is a header-name
  extent in the record of the observer where that macro is so defined, and
  only there. Nothing is expanded or guessed by Slip.
- **`#if` branches that differ per observer.** Each observer's record has
  its own skipped ranges. A text inside a group an observer skips is `not
  seen` there. A text that changes the group structure (it holds an
  `#endif`, or opens a group) puts a skipped extent's end inside it or
  between the neighbours: steps 2 or 4 fail in that observer.
- **Dialects.** Each observer lexes with its own options. A header shared
  by a C and a C++ observer is checked under each; if the C reading puts
  the text inside a string (`R"(` is not a raw string there), step 2 fails
  in the C observer and the run is not verified. That is the right answer:
  the edit changes that observer's program.
- **Files no observer reads / sites no observer sees.** Nobody can claim
  there. A text carried there by a copy is `unseen` over the run and fails.

### 2.6 The lexical frame (second stage)

P1 above is exact for the inserted text and its two neighbours. The frame
makes the rest exact too, for every edit kind.

- **Map.** For every instance of an owned file an observer enters, its
  shard records `(file, ordinal, H)` where `H` is the frame digest of §2.1
  (a sum, so tokens can be subtracted). For each of its own `replace`
  claims it records the claim's contribution `c`: the sum over its
  extents that have an endpoint inside the claimed range. New optional
  shard section; 24 bytes per owned instance, 16 per claim.
- **Verify.** For each instance of an overlay file: sum the post-image
  extents that have no endpoint inside an applied span's post range, each
  mapped to pre-image offsets through the overlay's spans (`OVLY` v2 has
  them). Compare with `H` minus the contributions of this observer's own
  claims at the applied spans. Equal: the frame **holds**. Unequal: the
  frame **differs**, and the run is not verified (`frame`, with the file
  and observer). An applied span this observer did not claim subtracts
  nothing: if the observer read those bytes as tokens after all, the sums
  differ and it fails closed.
- It needs no pre-image trace at verify time and no per-token storage.
- An instance present on one side only (an `#include` line was edited) is
  reported as such; whether that is a failure or a declared change is
  decided in the package (L8), not here.

Stage 1 (P1) closes WP-174's class and unblocks removal of the scanner.
Stage 2 is recommended before a release candidate; it is not on the
migration's critical path.

## 3. Question 2: the interim. Yes, with guard G1

**Round 13 can merge now behind this guard.**

> **G1.** An edit set with at least one `insert` edit is refused (state
> `refused`, before apply builds anything) when **any observer of the
> plan** (selected or not) has a command-line argument that can make a
> header unit or a module map known to clang:
> an argument that starts with `-fmodule` (this covers `-fmodules`,
> `-fmodules-ts`, `-fmodule-file`, `-fmodule-map-file`, `-fmodule-header`,
> `-fmodule-name`), `-fimplicit-module`, `-fprebuilt-module`,
> `-fprebuilt-implicit-modules`, `-fbuiltin-module-map`, `-fcxx-modules`;
> or is `-Xclang`, `-cc1` or `-include-pch`; or is an unexpanded `@file`;
> or `-x` with a `c++-module`, `c++-header-unit`, `c++-user-header` or
> `c++-system-header` language; or `/headerUnit`, `/translateInclude`
> (any case, with `/` or `-`); or whose main file ends in `.cppm`, `.ccm`,
> `.cxxm`, `.c++m` or `.ixx`.

**Why it is sound** (read in clang 19.1.7, `clang/lib/Lex/Preprocessor.cpp`
`LexAfterModuleImport` and `PPDirectives.cpp` `HandleHeaderIncludeOrImport`):
after an `import` identifier at top level (from the file or from a macro,
`LexLevel == 1`), with `CPlusPlusModules`, clang lexes a header name. Then
exactly one of these happens:
- the sequence ends in `;` and the header is not found: "file not found",
  an error;
- it is found and no module is known for it: `err_header_import_not_header_unit`
  (`PPDirectives.cpp:2490`), an error;
- there is no `;`: "this is not a pp-import after all"; the `header_name`
  token is given to the parser, which accepts one only in an import
  declaration (`Parser.cpp:2575`): an error;
- a module is known for the header: it compiles. A module is known for a
  header only through a module map or a header-unit module file, and those
  reach clang only through the arguments G1 lists. (Erratum, WP-174 I0
  reviews o and p: not only. An implicit PCH, default configuration files
  and the environment also reach clang; `spec/edits.md` §4.2 lists them and
  why each is safe today; its list of G1's arguments also supersedes the
  box above.)

So in a translation unit that clang compiles (the standing premise of every
proof in reviews b to n: "sources clang rejects" are non-findings), without
those arguments, no header name is formed after `import` anywhere, in any
dialect, with or without macros or token pasting. WA-n1 and all its
variants need the fourth case.

The brief's two example guards are weaker or stronger than needed:
- "any observer formed a header-unit import" asks Kiln, and is unsound if
  Kiln and clang differ on when an import sequence starts;
- "an `import` identifier can start an import sequence" cannot be decided
  from one file's bytes (`#define IMP import` in another header; `imp##ort`);
- "no C++20 observer" would be sound but would refuse libc++'s own build.

G1 is decided from the plan alone, needs no Kiln and no lexing, and is
expected to hit no observer of the LLVM or libc++ plans. The package
counts that (acceptance below).

**Conditions of the merge** (package I0, small):
1. G1, with a named refusal cause, in the driver where the edit set meets
   the plan (`slip_cli` transform `reduce`/`check`), and stated in
   `spec/edits.md` §4.2 next to the `import` directive text.
2. Tests, non-`zz` (operator rule):
   - WA-n1 and its five variants and the two macro forms, end to end, with
     an observer whose command has `-std=c++20 -fmodule-file=…`: refused by
     G1. Without the module argument the test records that clang rejects
     the source (the premise), with clang 19 where installed.
   - SF-n1: `m133_src(16, true)` accepted (kills M13-3).
   - SF-n2: MN1's and MN2's killers refused.
   - SF-n3: MN4's killer accepted.
3. Three clang probes kept under the test's data, one per error case above,
   each on every WA-n1 variant: rc ≠ 0 without a module argument. They are
   G1's evidence.
4. One count on the corpus plans: observers G1 would refuse. Expected 0.
5. The full gate.

What the merge does **not** claim: that round 13's scanner has no other
difference from clang. It has no other *known* one, it is strictly closer
to clang than what is on main (round 10: WA-k, WA-l, WA-m are open there),
and every site of the migration sample reads with one live state. That is
enough for wraps to proceed while the redesign is built; the scanner is
then removed, not fixed further. **No fix round 14.** A new scanner
divergence found before stage C is recorded as a case of the acceptance
set (§4) and, if it is reachable without unusual bytes, guarded like G1.

## 4. Question 3: what survives

**Unchanged:**
- The format: `InsertClaim` (`at`, `side`, `rank`, `token`, pieces), shard
  section 38, `EDTS` section 2, the site key, the identity. Site facts and
  lexical obligations are new optional sections beside them.
- Reduce: collapse, votes, unanimity, `divergent`, `contested`, travel,
  the counters, the `DependentWithInsertions` refusal. One added rule
  (facts that differ are divergent).
- Apply: composition, order, runs and source gaps, `settle` and *Lines*,
  the clamp (byte half), spelled obligations and their ranges through
  copies, `POST_MAX`, spans, patch, journal, writer.
- Verify: Decision 7 and everything of §10.
- Tests that carry over as they are: `slip_model --test insertions` (7),
  `slip_reduce --test insertions` (16), `slip_cli --test insertions` (4)
  and `gstr`; in `slip_apply --test insertions` every test of order,
  travel, layout, bytes and obligations (rounds 1 to 5's `insert_*`,
  `fr3_*` layout, `fr4_*`/`fr5_*` order and the rearranged-root oracle,
  the identity-copy differentials `run-diff.sh`).

**Replaced (stage C):** the lexing in apply listed in §2.3, with its lib
tests (`live_states_past_the_bound_are_blind`,
`header_name_scans_are_shared_soundly`, `a_line_start_is_part_of_a_state`,
`splice_open_matches_clang_and_kiln_readers` stays: it is layout).

**The acceptance set (`lexfit`).** Every reproduction of reviews b to n,
and every probe the rounds kept, becomes one row of a data-driven table
that does not name the mechanism:

```
case     := source files (bytes, exact), observers (argv each), the insertion(s)
            (file, at, side, rank, text), optional other edits and copies
clang    := same | differs | rejects      per observer: `clang++-19 -dump-tokens` of pre and post
                                          (the reviews' `cl-*.py` oracle, moved into the harness)
expected := the weakest verdict allowed
```

The one law, checked for every row: **`clang = differs` in any observer ⇒
the run is not verified** (refused at map, refused by a guard, or a failed
obligation). A row where `clang = same` and the run is not verified is an
over-refusal: allowed, listed with its cause, and counted against a budget
that may only go down. Sources:
- the non-`zz` tests `fr4_*` to `fr13_*` whose assertion is lexical (their
  shapes become rows; where the test asserted `Invalid`, the row's law
  applies; where it asserted acceptance with a clang check, `expected` is
  "verified");
- the `zz` probe sets: re-check l's 498, m's 660, n's (`zz_review174n.rs`,
  incl. the 41 mutant killers), round 13's 94 (`zz_fr13_probe.rs`), and the
  earlier rounds' sets under `.build/review-174/b` … `k`;
- WA-n1's variants with a built header unit (the row's observers carry
  `-fmodule-file`), which the new design must fail in verify, not by G1;
- OR-m1 and SF-n1 as rows whose `expected` becomes "verified".

The table runs against **whatever decides today**: first the round-13
scanner (so it is a regression suite from day one, before Kiln's record
exists), then scanner plus obligations (stage B), then obligations alone
(stage C). Stage C's gate is: the law holds on every row with the scanner
off.

A row where the law fails only because Kiln and clang lex differently is a
Kiln defect: it goes to K2 with its bytes, and the divergence guard (§5)
must refuse it until Kiln is fixed. No such row may be left "expected
fail".

## 5. Kiln and clang: the divergence guard and the differential

Known today from the rounds (each is a Kiln/clang lexical difference, not
an apply bug, and each affects every Slip verdict on such a file):
- a splice whose line ending is `\n\r` (clang: one splice; Kiln and GCC:
  splice then line ending) — round 9;
- NULs in the white space of a block comment closer's splice — round 10;
- to be measured, not assumed: NUL elsewhere, a BOM not at the start,
  Unicode white space (U+0085, U+00A0, …) in code, trigraph handling per
  dialect, `#error`/`#warning`/`#pragma mark` rest-of-line, header names
  after `#pragma GCC dependency` and `include_alias`, mid-line `import`
  sequences, `<=>=` before C++20, C89 `//`.

**Guard G2 (apply, bytes only, stays after stage C):** insertions in a file
are refused when the file's bytes hold a member of the *divergence table*.
At the start the table is: a NUL; a `\r` not followed by `\n`. (The
`\n\r` splice difference needs such a lone `\r`: in `\`, `\n`, `\r`, `\n`
both readers see one splice and one line ending, which a `lexfit` row
pins. A test for the bytes `\n\r` alone would refuse every CRLF file with
a blank line.) Each entry names its Kiln defect in
`docs/requests/kiln-workarounds.md` and is removed when the differential
shows Kiln and clang agree. Entries are byte tests with no lexing; a new
one is added only with a `lexfit` row that needs it. (Neither occurs in
the 8,801 source files of LLVM 19.1.7's `llvm`, `clang` and `libcxx`
`include`, `lib` and `src` trees.)

**The differential (`cargo xtask lexdiff`, package L7).** For a set of
observers: Kiln's lex record of each owned file instance against clang's
`-dump-tokens` (tokens whose spelling is in that file), by offsets. It
runs on all `lexfit` sources in each row's dialects and on the corpus
sample. Every mismatch is a K2 item with the smallest file that shows it.
This is where "Kiln and clang read the same bytes differently" is now
hunted: systematically, on one lexer, and for the benefit of every Slip
verdict.

## 6. Question 4: work packages

Stages, so that no moment is less safe than the one before:
- **A (now):** round 13 + G1 merged. The migration's wraps proceed.
- **B:** obligations and their check added; the scanner still runs.
- **C:** the scanner and its spec text removed, when `lexfit` passes
  without it.

| Package | What | Needs | Trusted base | Parallel with |
|---|---|---|---|---|
| **I0** interim | G1, the SF-n1 to SF-n3 and WA-n1 pins, the clang probes; merge round 13 (§3) | nothing | no | all |
| **L1** spec | `spec/edits.md` §4.2 (site facts; the map-side rule restated on the record), §6, §7.1 (*Context* replaced by the obligation; clamp; G2); `spec/verify.md` new section "Lexical obligations" (§2.4 here, word for word) and the run rule; `spec/model.md` sections; `spec/kiln-interface` entry for the lex record | this document | review as trusted-base text | I0, L2, L7a |
| **L2** formats | `slip_model`: `insert_sites` (shard, edit set), overlay `lex`, verify shard `lexical`, result fields; readers' guards, one row per field; old files read unchanged | L1's grammar (§2.2, §2.3 here suffice to start) | no | I0, L7a |
| **L7a** acceptance harness | `lexfit`: the table format, the clang oracle, conversion of **every** b to n reproduction and probe set (§4), run against the round-13 scanner; the over-refusal budget | clang 19 | no (it is the judge: independent review of the conversion's completeness, by list against the review files) | I0, L1, L2 |
| **K1** Kiln, **for Thursday** | the lex record (§2.1; request text in §7) | Kiln thaw | Kiln's | — |
| **L3** door | `slip_kiln::lexrec` over K1; `Tokens::{lex_starts, is_token_start, kinds_around, kind_at}` moved onto it; the site query of §2.2. Until K1 lands: the trait and an in-memory double only, **no provisional re-lex** | K1 (trait: none) | yes (it feeds the check) | L5, L6 |
| **L4** producers | site facts written by `slip_script`'s insert operation and by the migration's wrap producer; refusal when not claimable; reduce's divergence rule | L2, L3 | no | L5, L6 |
| **L5** apply | emit `LexObligation`s at root and through every copy (after `settle`, from `Mark::Item`); `Expect` only under §2.3's condition; G2. Scanner untouched (stage B) | L2 | no (a missing or misplaced obligation is caught: see L6's property test) | L3, L4, L6 |
| **L6** the check | verify job: select files, §2.4 steps 1 to 5 over the trait, section `lexical`, conclude and report. Property test: over generated sets (reuse round 2's 31,000-set generator), every inserted text in the post-image has exactly one obligation with its exact range | L2, L3's trait | **yes**; independent review asks one question: is there an insertion whose text Kiln reads other than as plain whole tokens between unchanged neighbours, that passes? | L4, L5 |
| **L7b** differential | `cargo xtask lexdiff` (§5); first K2 batch | K1, L3 | no | L8 |
| **K2** Kiln, **for Thursday**, then rolling | lexical differences from clang, with bytes (§5's list, then L7b's findings) | L7b for all but the first two | Kiln's | — |
| **L8** frame | §2.6: the shard section, per-claim contributions, the verify comparison, the report | K1 (digest or sink), L2 | **yes** | L7b, L9 |
| **L9** removal (stage C) | delete the scanner (§2.3), shrink §4.2/§7.1, flip OR-m1 and SF-n1 rows to "verified"; cost check | L4, L5, L6 merged; `lexfit` law holds with the scanner off; G1 removed only when WA-n1's built-header-unit rows fail in verify | review: the law on every row; nothing in apply reads a token | — |

Nothing here is **critical** for Kiln: I0 keeps the migration moving until
Thursday. K1 is the one dependency of the redesign; ask for it first on
Thursday, ahead of K2.

**Acceptance per package (beyond the gate):**
- **I0:** §3's five conditions.
- **L2:** round-trip, normalisation, omission when empty, one reader-guard
  row per new field; every existing shard, edit set and overlay fixture
  byte-identical.
- **L5:** obligations at root equal obligations through an identity copy at
  depths 1 to 3 (the existing differential, extended); `Expect` absent in
  each of the four cases of §2.3; G2's two entries.
- **L6:** each failure kind (`cut`, `not_plain`, `empty`, `neighbour`,
  `unseen`) from a hand-built record; then end to end on `lexfit`.
  Mutations to kill: step 1 taken for a token extent; `lo` or `hi` only in
  step 2; a non-plain token accepted; `edge` not compared; `ctx` not
  compared; absent `Expect` accepted with a directive neighbour; "holds in
  one instance" overriding "fails in another"; `unseen` passing; a failed
  obligation not reaching conclude.
- **L7a:** a list, row id against review finding and probe id, that an
  independent reviewer checks against `.build/review-174/*/findings.md`
  and the probe files; the law holds on every row under round 13 + G1 +
  G2, or the row is a new finding.
- **L8:** a replace-only run and an insert-only run on the corpus `rename`
  recordings: frame holds for every observer; a planted far effect (a wrap
  that changes a later header-name read) differs; shard growth and time
  within the cost guide.
- **L9:** apply's time on the Q6 set (1,202 files) at or below main's
  before WP-174's scanner; `compose.rs` has no function that classifies a
  byte as part of a token, comment or directive (a lint in `xtask`:
  the removed names do not reappear).

**Cost summary.** Apply: back to O(bytes written), no per-file scan.
Verify: no extra parse; per obligation two binary searches in a record of
at most 8 bytes per token of the overlay files that observer reads, freed
with the unit. Map: O(1) per claim; stage 2 adds one hash per token of
owned files and 24 bytes per owned file instance to a shard. Reduce:
unchanged, still independent of the number of observers.

## 7. Request K1, as text for kiln-helper (it cannot read Slip)

> **Lex record (for Thursday; design part: the representation and where
> it hooks are yours, the semantics below are fixed).**
> Slip needs to know how the preprocessor *actually* lexed the bytes of
> selected files in a parse, not what a fresh `Lexer` in `LexMode::Normal`
> would make of them. Today Slip re-lexes a file from offset 0 in normal
> mode (`token_end_split`, a `Lexer::new_in_range` loop), which differs
> from the preprocessor's reading wherever it changes mode or skips:
> header names (`#include`, `__has_include`, `import <…>` in an import
> sequence, including through macros), skipped conditional groups,
> raw-read lines (`#error`, `#warning`, `#pragma mark`), and anything
> else you do.
>
> Please keep, on request (`PpOptions`, like `pp_record`), for the files
> a caller-supplied predicate selects when a file is entered, per file
> *instance* (each entry of a file separately, in entry order):
> 1. the ordered, disjoint extents `[lo, hi)` in bytes of the file as
>    loaded of: every token the preprocessor took from the file's lexer,
>    as finally consumed (after push-back or re-lex in another mode);
>    every comment; every range it skipped without lexing as tokens
>    (groups not taken, anything else);
> 2. per token, a small context value: the lexer mode; whether the token
>    is part of a directive (including its `#`, and `import`/`module`
>    directive lines the preprocessor handles); whether it was read while
>    collecting a function-like macro's arguments. Slip only compares
>    contexts for equality and tests "normal mode, not in a directive, not
>    in macro arguments". Any state you have that changes how following
>    bytes lex should make the value differ;
> 3. queries: the extent containing or following an offset; the last
>    token ending at or before an offset; iteration over a range;
> 4. optionally for a second, larger set of files, without keeping
>    extents: per instance a 128-bit wrapping sum over all its extents of
>    a hash of `(lo, hi, extent kind, context)`; or a per-extent sink
>    Slip can sum from. Whichever is cheaper for you.
>
> Property to state and test in Kiln: the record is written where the
> preprocessor takes a token from a file lexer (`lex_raw_from` at
> `fd3b10ed0`) and where it skips, so it cannot disagree with the parse.
> Targets: at most 8 bytes per extent kept; no cost for unselected files;
> under 2% of front-end time with all non-system files selected. Tests we
> would like on your side: `#include <a"b.h> /* x" */`; `#if
> __has_include(<a'b.h>)` and the same through `#define HI
> __has_include`; `import <a".h>;` mid-line and through `#define IMP
> import` (C++20, with a header unit); a skipped group holding `/*` and
> `"`; `#error it's`; a file included twice with different `#if`
> outcomes; `F(a, b)` spread over lines.

**K2, first batch (for Thursday):** (1) a line splice followed by `\n\r`:
clang reads `\`, `\n`, `\r` as one splice, Kiln ends the splice at `\n`
(`a\⏎␍b` is `ab` to clang, `a` and `b` to Kiln; likewise `>\⏎␍>`);
(2) `*\`, NUL, `\n`, `/` closes a block comment for clang
(`isEndOfBlockCommentWithEscapedNewLine`), not for Kiln. Further items
come from `lexdiff`.

## 8. What the coordinator should watch

- **L3 must not ship a provisional record built by re-lexing.** That is
  the bug class again, one crate over. Until K1 lands, L6 is tested on a
  hand-built record and nothing reaches a verdict.
- **Absent expectation is the conservative side.** Every shortcut in L5
  ("could not tell the neighbour") must end in an absent `Expect`, never
  in a guessed one. Reviewers of L5 check exactly that.
- **`lexfit`'s law is about clang; the mechanism is about Kiln.** The gap
  between the two is G2 plus K2, and it must be visible: a row never
  passes by being marked "Kiln differs".
- **G1 leaves with the scanner, not before**, and only when the
  built-header-unit rows fail in verify on Kiln's record (which also
  tests that Kiln's import sequence matches clang's).
- Fix briefs for the new packages name the class as: *a second reader*.
  Any code outside Kiln that decides where a token starts or ends, or
  whether bytes are a comment, a literal or a directive, is the defect,
  whatever its answer.
