# Namespace migration: raw facts, fact blobs, the fold engine and the basis

> Status: draft. Introduced by work package WP-175 (M4-F2).
> Design rationale: `docs/design/09-namespace-migration.md` §3.2–§3.5, §4, §5.1–§5.2 and §14.

This specification defines the on-disk formats, fold semantics, staleness
detection and consulted-entry invalidation used by multi-round namespace
migration. It is split into a standalone spec (`spec/migrate.md`) rather than
a section of `spec/edits.md` because the full format and rule specification
exceeds 300 lines.

## 1. The migration rule

A migration rule (`MigrateRule`) names a non-empty source namespace path
`from` and a distinct non-empty destination namespace path `to`:

```
MigrateRule := from: list<bytes>    non-empty; each component is a plain C++ identifier
               to:   list<bytes>    non-empty; each component is a plain C++ identifier; to != from
```

A plain C++ identifier matches `[A-Za-z_][A-Za-z0-9_]*` and is not a C++
keyword or alternative representation (`spec/edits.md` §3).

In JSON:

```json
{ "from": ["legacy"], "to": ["acme"] }
```

## 2. Per-file raw fact blobs (`FactBlob`)

A **raw fact** is a pure function of one translation unit, the migration rule
and the file ownership classes (`spec/edits.md` §2.1). A raw fact must never
depend on the stay set, the policy, a basis or any other observer. Filtering a
fact by "moves" or "stays" in the map phase is a defect.

Per-file raw facts are stored as content-addressed blobs under `<store>/blobs/<digest>`
(`spec/edits.md` §10.4), where `<digest> = BLAKE3(bytes)` is the content digest
of the encoded `FactBlob`. A writer must check whether `<digest>` is already in
the store and must not rewrite an existing blob. A reader must verify
`BLAKE3(bytes) == id` before decoding.

### 2.1 Binary encoding

```
FactBlob := format: uv              must be 1 (FACT_BLOB_FORMAT)
            file:   path            canonical absolute file path (is_file_path)
            rows:   list<FactRow>   non-empty; strictly ascending by `kind`

FactRow  := kind:    uv             >= 1
            payload: bytes          canonical encoding of fact kind `kind`
```

Invariants checked by `FactBlob::from_bytes` and `FactBlob::validate`:

| # | Rule | Error kind |
|---|---|---|
| 1 | `format == 1` | `UnsupportedVersion` |
| 2 | `file` is a canonical file path (`is_file_path`) | `Malformed` |
| 3 | `rows` is non-empty | `Malformed` |
| 4 | Every `row.kind >= 1` | `Malformed` |
| 5 | `rows` are strictly ascending by `kind` | `Malformed` |
| 6 | For built-in kinds `1..=5`, `row.payload` satisfies that kind's decoder and invariants | `Malformed` |
| 7 | For unknown kinds `kind >= 6`, `row.payload` is accepted verbatim | — |

Rule 7 guarantees forward extensibility: later packages (M4-F3, M4-F5, …) add
new fact kinds (`kind >= 6`) in the same shard section and the same `FactBlob`
format (`format = 1`) with no version change to existing blobs.

### 2.2 Built-in fact kinds (`1..=5`)

#### Kind 1 — `ownership` (`FACT_KIND_OWNERSHIP`)

Records program-wide entities under `from` observed in `file`, read from
`slip_digest`'s `Output::made` and `Output::fixed` (`FixedAs::M`) lists
(`spec/landed/verify/WP-146.md`):

```
OwnershipFact  := entities: list<OwnershipEntry>   non-empty; strictly ascending by `key`
OwnershipEntry := key:            digest           pre-image KeyId under `from`
                  kind:           KeyKind          spec/digest-kinds.md §3.1
                  dependency:     bool             0 = owned/rebuilt, 1 = dependency (S1)
                  name:           str              non-empty qualified display name
                  namespace_path: list<bytes>      enclosing namespace path (components non-empty, no NUL)
```

#### Kind 2 — `defined` (`FACT_KIND_DEFINED`)

Records functions and variables with external linkage under `from` (excluding
builtins) that are defined versus declared without definition in `file` (S2).
Deleted, defaulted and pure-virtual functions count as defined.

```
DefinedFact := defined:       list<digest>   strictly ascending
               declared_only: list<digest>   strictly ascending; disjoint from `defined`
```

At least one of `defined` or `declared_only` must be non-empty.

#### Kind 3 — `members` (`FACT_KIND_MEMBERS`)

Records every owned `namespace` opening under `from` in `file`:

```
MembersFact      := openings: list<NamespaceOpening>   non-empty; strictly ascending by `open_offset`
NamespaceOpening := namespace_path:    list<bytes>     non-empty; components non-empty, no NUL
                    is_inline:         bool
                    open_offset:       uv              file byte offset of opening start
                    body_lo:           uv              byte offset immediately after `{`
                    body_hi:           uv              byte offset of `}`
                    close_offset:      uv              byte offset immediately after `}`
                    members:           list<MemberUnit>      strictly ascending by (lo, hi, key)
                    barriers:          list<MemberBarrier>   strictly ascending by (lo, hi, kind)
                    has_skipped_group: bool            true iff a skipped conditional group lies at member level

MemberUnit    := lo: uv, hi: uv, key: digest           body_lo <= lo < hi <= body_hi
MemberBarrier := lo: uv, hi: uv, kind: BarrierKind     body_lo <= lo <= hi <= body_hi
BarrierKind   := directive = 1 | include = 2 | macro_expansion = 3 | unrecognised = 4 | skipped_group = 5
```

Offsets must satisfy `open_offset <= body_lo <= body_hi <= close_offset`.

#### Kind 4 — `primaries` (`FACT_KIND_PRIMARIES`)

Records S7 template dependency edges from explicit or partial specialisations,
explicit instantiations and written deduction guides to their primary template
(and any intermediate partial specialisation):

```
PrimariesFact := links: list<PrimaryLink>   non-empty; strictly ascending by (dependent, primary)
PrimaryLink   := dependent: digest
                 primary:   digest          dependent != primary
```

#### Kind 5 — `existing` (`FACT_KIND_EXISTING`)

Records entities already declared under `to` (residents), partitioned by
`slip_digest::is_program_wide` (`spec/landed/digest/WP-144.md`):

```
ExistingFact  := program_wide: list<ExistingEntry>   strictly ascending by `key`
                 local:        list<ExistingEntry>   strictly ascending by `key`; disjoint from `program_wide`
ExistingEntry := key:  digest
                 kind: KeyKind
                 name: str                           non-empty display name
```

At least one of `program_wide` or `local` must be non-empty.

## 3. Shard section 40 (`facts`)

Section id **40** (`facts`) of a `SHRD` container (`spec/model.md` §8) carries
the sixth fact — the **observer fact** — together with the content digests of
that observer's per-file `FactBlob`s. Section ids `35..=39` remain unassigned
by this spec.

```
Facts := rule:        MigrateRule
         pp_complete: bool          1 iff preprocessing completed cleanly
         blobs:       list<digest>  strictly ascending FactBlob content digests (may be empty)
```

Invariants:

| Rule | Offset | JSON path |
|---|---|---|
| phase is `map` | first byte of section payload | `sections.facts` |
| status is `ok` or `diagnosed` | first byte of section payload | `sections.facts` |
| `rule` satisfies §1 | offending component or `rule` | `sections.facts.rule…` |
| `blobs` strictly ascending | offending digest | `sections.facts.blobs[i]` |

## 4. The fold engine

The fold (`slip_reduce::fold`) is a pure, deterministic function over the
round's map shards, the blob store, optional pre-image source files, the
migration rule, the policy, pins from earlier rounds, and zero or more
pluggable `FoldRule` implementations.

### 4.1 Streaming and observer-order independence

1. The engine streams shards one by one in plan order, checking each shard's
   header, phase (`map`), presence of section 40 (`facts`) and rule equality.
   A missing shard or a shard lacking `facts` is an error (`MissingObserver`);
   a missing observer is never folded as "saw nothing".
2. The engine records the observer set `observers` (sorted) and accumulates
   distinct blob multiplicities in a map keyed by `Digest`. Each `Shard` is
   dropped immediately after reading its `facts` section, keeping peak memory
   independent of observer count.
3. Each distinct `FactBlob` is fetched once in ascending `Digest` order, its
   content digest is verified (`BLAKE3(bytes) == blob_id`), and its rows are
   ingested into canonical sorted maps/sets. Because ingestion visits distinct
   blobs in canonical `Digest` order and merges with commutative, idempotent
   operations (set union, boolean OR, deterministic lexicographical tie-break),
   the fold output and basis digest are completely independent of observer order.

### 4.2 Policy resolution

Policy entries (`§7`) are resolved against the entities observed across all
blobs:

- `stay <target>` and `moves <target>` match entities whose display name equals
  `<target>`, or (when `<target>` contains no `(`) function signatures whose
  qualified name before `(` equals `<target>`.
- `stay-namespace <path>` matches every entity whose `namespace_path` has
  `<path>` as a prefix.
- `allow-overload <target>` matches against observed entities under `from` or
  residents under `to`.
- Any `stay`, `stay-namespace`, `moves` or `allow-overload` entry that matches
  no entity in any observer fails the fold with `PolicyNamesNothing`:
  `policy: `<directive> <target>` names no entity in any observer`.

### 4.3 Stay set fixed point (S1, S2, S3, S6, S7 + pluggable rules)

The stay set maps `KeyId -> non-empty sorted set of StayReason`:

1. **S1 (`S1Dependency`)**: every entity with `ever_dependency == true` in any
   ownership fact stays.
2. **S2 (`S2DeclaredOnly`)**: every entity in `union(declared_only) \ union(defined)`
   that is not matched by policy `moves` stays. (`moves` overrides S2 only;
   never S1.)
3. **S3 (`S3Policy`)**: every entity matched by policy `stay` or `stay-namespace` stays.
4. **S6 (`S6Pin`)**: every entity in `pins` stays.
5. **Fixed-point loop**: repeatedly apply:
   - **S7 (`S7Primary`)**: for every `PrimaryLink { dependent, primary }`, if
     `primary` is in the stay set, add `(dependent, S7Primary)`.
   - **Pluggable `FoldRule::step_stay`**: each registered rule inspects the
     current stay set and returns `(key, reason)` pairs to add.
   Stop when a full iteration adds no `(key, reason)` pair.

The `kept` list in `StaySetPart` is the stay set minus entities that are
dependency entities in *every* observer that declares them (`ever_dependency &&
!ever_owned` with reason set `[S1Dependency]`).

### 4.4 Block dispositions (M1–M3) and file-byte runs

For each owned namespace opening `(file, open_offset)` merged across all
observers (union of `members`, union of `barriers`, OR of `has_skipped_group`):

- **M1 (`AllMovers`)**: no member is in the stay set (`runs` is empty).
- **M2 (`AllStayers`)**: every member is in the stay set, at least one member
  exists, and `has_skipped_group == false` (`runs` is empty).
- **M3 (`Mixed`)**: otherwise — including when every visible member is a stayer
  and `has_skipped_group == true` (`09` §5.2).

For `Mixed` openings, stayers sorted by `(lo, hi, key)` are grouped into
maximal `StayerRun`s. Two consecutive stayers merge into one run iff:

1. No mover lies in `[cur_hi, next_lo)`,
2. No barrier lies in `[cur_hi, next_lo)`, and
3. When pre-image file bytes are available, the slice `bytes[cur_hi..next_lo]`
   consists solely of ASCII whitespace and C++ comments (`//…` and `/*…*/`).

### 4.5 Pluggable fold rules

Later packages plug new fact kinds and fold rules into the engine via
`slip_reduce::fold::FoldRule`:

```rust
pub trait FoldRule {
    fn name(&self) -> &'static str;
    fn fact_kinds(&self) -> &[u64];
    fn ingest(&mut self, file: &[u8], kind: u64, payload: &[u8], multiplicity: u64) -> Result<(), String>;
    fn step_stay(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String>;
    fn finish_file(&mut self, file: &[u8], ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> { Ok(Vec::new()) }
}
```

## 5. The basis format (`BASI` v1 and parts)

The folded decisions are frozen as a `BASI` container (`BasisRoot`, version 1)
referencing content-addressed part blobs: one `StaySetPart`, one
`ResidentsPart`, one `PinsPart`, and one `FileBasisPart` per owned file with a
non-empty entry.

### 5.1 Root container (`BASI`, version 1)

Container kind `BASI`, version `1`, one required section `1` (`basis`):

```
BasisRoot        := rule:      MigrateRule
                    policy:    list<PolicyEntry>         strictly ascending by (kind, target)
                    observers: list<digest>              strictly ascending ObserverIds
                    stay_set:  digest                    content digest of StaySetPart
                    residents: digest                    content digest of ResidentsPart
                    pins:      digest                    content digest of PinsPart
                    files:     list<BasisFilePartRef>    strictly ascending by `file`

BasisFilePartRef := file: path                           canonical file path (is_file_path)
                    part: digest                         content digest of FileBasisPart
```

The basis root identity is the tagged digest (`spec/model.md` §3):

```
BasisId = H("slip.migrate.basis.v1", encode(rule, policy, observers, stay_set, residents, pins, files))
```

### 5.2 `StaySetPart` (blob, format 1)

```
StaySetPart := format:  uv               must be 1 (BASIS_PART_FORMAT)
               entries: list<StayEntry>  strictly ascending by `key`
               kept:    list<digest>     strictly ascending; every key present in `entries`

StayEntry   := key:     digest
               reasons: list<StayReason> non-empty; strictly ascending

StayReason  := s1_dependency = 1 | s2_declared_only = 2 | s3_policy = 3
             | s4_adl = 4 | s5_collision = 5 | s6_pin = 6 | s7_primary = 7
```

### 5.3 `ResidentsPart` (blob, format 1)

```
ResidentsPart := format:         uv                  must be 1
                 existing:       list<digest>        strictly ascending
                 existing_local: list<LocalResident> strictly ascending by (key, file)

LocalResident := key: digest, file: path             is_file_path(file)
```

### 5.4 `PinsPart` (blob, format 1)

```
PinsPart := format: uv             must be 1
            pins:   list<digest>   strictly ascending
```

### 5.5 `FileBasisPart` (blob, format 1)

Emitted only for files with `!blocks.is_empty() || !extensions.is_empty()`. A
map job loads `FileBasisPart` lazily only for the files it reads.

```
FileBasisPart    := format:     uv                   must be 1
                    file:       path                 is_file_path(file)
                    blocks:     list<BlockDecision>  strictly ascending by `open_offset`
                    extensions: list<FactRow>        strictly ascending by `kind` (>= 1)

BlockDecision    := open_offset: uv
                    body_lo:     uv
                    body_hi:     uv
                    close_offset: uv
                    disposition: BlockDisposition
                    runs:        list<StayerRun>     empty unless disposition == mixed

BlockDisposition := all_movers = 1 | all_stayers = 2 | mixed = 3

StayerRun        := lo: uv, hi: uv, keys: list<digest>
                    body_lo <= lo < hi <= body_hi; non-overlapping; keys non-empty, strictly ascending
```

## 6. Staleness (`basis_stale`) and consulted entries (shard section 41)

### 6.1 `basis_stale`

Before reducing edits of a round planned under `expected: BasisRoot`,
`slip_reduce::fold::verify_basis` checks that the round's facts reproduce
`expected` and yields **no edit set** (`BasisCheckOutcome::Stale`) when any of:

1. **Observer mismatch**: an observer in `expected.observers` is missing or has
   no shard/facts (`basis_stale: observer <id> in basis is missing from round`),
   or an observer in the round is not in `expected.observers`
   (`basis_stale: observer <id> in round is not in basis`).
2. **Incomplete preprocessing**: any observer has `Facts.pp_complete == false`
   (`basis_stale: observer <id> did not complete preprocessing`).
3. **Content difference**: `folded.root_digest != expected.root_digest()`
   (`basis_stale: <first differing entry>`).

### 6.2 Shard section 41 (`consulted`)

Section id **41** (`consulted`) of a map shard (`spec/model.md` §8) records the
basis root digest the map job planned under and the sorted list of every entry
digest it queried — **positive and negative lookups alike**:

```
Consulted := basis: digest         BasisRoot::root_digest()
             keys:  list<digest>   strictly ascending consulted entry digests
```

Invariants: phase is `map`, status is `ok`, `keys` strictly ascending.

Consulted entry digests use six registered tags (`spec/model.md` §3):

| Query | Digest |
|---|---|
| stay set (`key`) | `H("slip.migrate.consult.stay.v1", key)` |
| program-wide resident (`key`) | `H("slip.migrate.consult.resident.v1", key)` |
| file-local resident (`key`, `file`) | `H("slip.migrate.consult.resident_local.v1", key ‖ bytes(file))` |
| pin (`key`) | `H("slip.migrate.consult.pin.v1", key)` |
| block decision (`file`, `open_offset`) | `H("slip.migrate.consult.block.v1", bytes(file) ‖ uv(open_offset))` |
| per-file extension (`file`, `kind`) | `H("slip.migrate.consult.file_ext.v1", bytes(file) ‖ uv(kind))` |

Given two bases (`old_root`, `new_root`) and each observer's `Consulted`
section, `slip_reduce::fold::observers_to_remap` computes the exact set of
changed entry digests (skipping unchanged file parts without loading them) and
returns every observer whose `basis != old_root.root_digest()` or whose `keys`
intersect the changed set.

## 7. Policy file text format

A policy file is UTF-8 text parsed by `slip_model::migrate::Policy::parse`:

- Comments begin with `#` and run to end of line; blank lines are ignored.
- Each non-blank line has the form `<directive> <target>`, where `<directive>`
  is one of `stay`, `stay-namespace`, `moves`, `allow-overload`, `adl-hook`.
- Leading `::` on `<target>` is stripped. For `stay-namespace`, `<target>` must
  be a `::`-separated sequence of plain C++ identifiers.
- Duplicate `(directive, target)` entries, unknown directives and missing
  targets are parse errors naming the 1-based line number.
- Parsed entries are sorted canonically by `(kind, target)`, so policy line
  order does not affect the basis digest.

## Tests

- `crates/slip_model/tests/migrate.rs` — reader guards and round trips for
  `FactBlob`, all five built-in fact kinds, unknown future fact kinds, shard
  sections 40 (`facts`) and 41 (`consulted`), `BasisRoot` (`BASI`), all four
  basis parts, `Policy::parse`, `BasisLookup`, and unlisted section ids `35..=39`.
- `crates/slip_reduce/tests/fold.rs` — fold engine unit tests, fixed-point S7
  chains, pluggable `FoldRule` extensibility, `basis_stale` checks,
  consulted-entry negative-lookup remapping, and the 2,400-shard / 3,000-blob
  cost-guide benchmark plus lazy per-file part loading verification.
- `crates/slip_refactor/tests/relocate_fold.rs` — end-to-end multi-observer C++
  parsing, raw fact extraction, blob deduplication (`facts-blob-written-once`)
  and fold tests covering every named test of WP-175.

## Open questions

- When WP-150 stage 3's ownership join lands on `main`, `ownership` folding in
  `slip_reduce::fold` can consume the shared join helper directly without
  changing `FactBlob` or shard section 40.
- S4 (ADL preservation) and S5 (destination collision detection) will plug into
  `FoldRule` and add fact kinds `>= 6` in later M4 packages without altering
  the formats specified here.
