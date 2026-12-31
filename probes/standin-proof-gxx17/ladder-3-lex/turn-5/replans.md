plans before the first judgment 3; round 2 by opening_not_written, 482 names; round 3 by opening_not_written, 1 name (clang::AttributeCommonInfo); units whose plan differs 1->2 305 of 356, 2->3 177 of 356; minutes per plan round 25.07 / 24.83 / 24.95

The headline is turn 4 and counts direct S6 pins. Round 2 also has
one S7 follower. **The larger opportunity for reuse is round 3.**
Units with identical edits accounted for 3.27% of round 2 worker CPU
and 24.60% of round 3 worker CPU across the placement and plan steps.

## Turn 5 in three lines

- Three plans, both extra folds after reduction for unwritten openings. Rounds took 25.92 / 25.67 / 24.85 minutes, with judgment 1 starting at minute 107.70.
- The same 482 S6 pins plus one S7 follower, then only `clang::AttributeCommonInfo`.
- Identical changes in 305 of 356 units and then 177 of 356. All 1,068 corresponding map shards matched turn 4 byte for byte.

## Why turn 4 needed three plans

Both extra plans came from the rule for an opening the planner could
not write. In both cases the next step after reading the plan was
**reduce**. There was no direct jump to another fold for an unwritten
specialization name. The saved `unwritten_openings` trace records
`whole_opening` for every new pin.

The order in `rounds/run.log` through the start of judgment 1 was

1. Steps file, store, database, compilers, survey, survey read,
   placement discovery, check, rediscovery, survey with placements.
2. Fold 1, plan round 1, reduce 1, plain map, plain map read 1.
3. Fold 2, plan round 2, reduce 2, plain map read 2.
4. Fold 3, plan round 3, reduce 3, plain map read 3, definition sets
   re-read 1 (229 readers), image 1, judgment 1.

Each plan round below starts at placement discovery and ends after
reading the plan. Times are minutes from `run-times.json`, rounded
after summing. The fold, reduction and plain map are separate. Each
round discovered and checked 356 units, rediscovered 122, 126 and
126 respectively, then planned and read all 356.

| Turn | Round | Discover | Check | Rediscover | Plan | Read | Total |
|---|---|---:|---:|---:|---:|---:|---:|
| 4 | 1 | 5.26 | 2.96 | 1.74 | 14.65 | 0.46 | 25.07 |
| 4 | 2 | 5.24 | 2.97 | 1.77 | 14.39 | 0.47 | 24.83 |
| 4 | 3 | 5.26 | 2.95 | 1.76 | 14.48 | 0.50 | 24.95 |
| 5 | 1 | 5.95 | 2.99 | 1.77 | 14.80 | 0.42 | 25.92 |
| 5 | 2 | 5.23 | 3.13 | 1.77 | 15.10 | 0.44 | 25.67 |
| 5 | 3 | 5.23 | 2.96 | 1.75 | 14.40 | 0.50 | 24.85 |

Turn 4 spent 73.42 minutes on the three rounds before counting
plan reads, 74.85 with reads. Judgment 1 started at minute 120.45.

## Which names stayed

I compared the sets of (name, key) in tab-separated columns 3 and 4
of the `S6` records from each `stay-explain.N`. The sets grew from
0 to 482 to 483 with no removals. Both turns have the same sets.
The [member list](opening-members.tsv) gives every name and key.
Filter on `listed_subject=yes` and `pinned_in_map=1` or `2`, then
deduplicate by key. The [opening items](opening-items.json) give the
refusals. Paths below are relative to `clang/include/clang`.

| Round receiving pins | Opening | Reason | New S6 names |
|---|---|---|---:|
| 2 | AST/ASTFwd.h:17 | `stay_not_honoured` | 473 |
| 2 | AST/Type.h:111 | `stay_not_honoured` | 7 |
| 2 | AST/Type.h:1678 | `unkeyed_unit` | 2 |
| 3 | AST/Attr.h:35 | `stay_not_honoured` | 1 |

`TypedefNameDecl` occurs at both of the first two openings. The trace
counts it once at the first. The drop from 5,177 to 4,694 movers is
**483** because `clang::IdentifierTable` also stayed under S7
(`primary_to_dependent`) through the new pin on
`clang::IdentifierInfo`. The last pin had no follower, leaving 4,693.

### Why AttributeCommonInfo appeared one round later

A **different opening** became unwritable after the first stays.
The declaration is `class AttributeCommonInfo;` at `AST/Attr.h:37`
and the definition starts at `Basic/AttributeCommonInfo.h:25`.
The three saved maps for `clang/lib/Sema/SemaExpr.cpp` show the change.

- In map 1 the replacement of `clang` with `llvm` included the
  `AttributeCommonInfo` key at **both** openings, `AST/Attr.h:35`
  and `Basic/AttributeCommonInfo.h:20`. There was no split for this
  key to repair. The refusal at `AST/ASTFwd.h:17` pinned `Attr` and
  413 attribute classes for the next fold.
- In map 2 those classes now had to stay. At `AST/Attr.h:375` the
  413 keys share one `Attrs.inc` directive with
  `DelimitAttributeArgument`, which has no final stay rule.
  The opening at line 35 now had a `stay_not_honoured` refusal.
  Line 37 also had a `tag_declares` refusal on the name. The other
  header's opening replacement still included the key. This is the
  split that map 2 detected. Its trace names `clang::AttributeCommonInfo`
  alone at `Attr.h:35:11`, step `whole_opening`.
- Fold 3 added that S6 pin. In map 3 the replacement in
  `Basic/AttributeCommonInfo.h` no longer includes the key.
  The opening refusal in `Attr.h` remains, but there is no new split
  requiring another plan.

## Which plans changed

I matched all 356 shard filenames across maps 1–3 and compared each
turn 4 shard byte for byte with its turn 5 counterpart. For each
identical pair I used the original Slip binary at `8c7e7c25cff3` once
and compared SHA-256 of the complete `slip dump "$shard" | jq -S '.sections.edits'`
output across rounds. No fields were dropped and array order was
preserved. There was no rerun or rebuild.

| Maps | Different | Equal | Claims differ | Subjects differ | Reports differ | Files differ |
|---|---:|---:|---:|---:|---:|---:|
| 1 → 2 | 305 | 51 | 305 | 305 | 262 | 128 |
| 2 → 3 | 177 | 179 | 177 | 177 | 177 | 0 |

No other field differed, including `transform`. Of 356 units, 177 changed
twice, 128 changed only in round 2, and 51 never changed.

### What the previous plan could tell us

I checked which units had at least one newly staying key among their
**previous** `edits.subjects[].id` values. In both comparisons, including
the follower, the resulting set exactly matched the units whose edits
changed. Other inputs may have dependencies outside that set. A general safety
test for reuse would need to cover them.

- Map 1 had a new S6 key in 297 units. The other eight changed units
  had the S7 follower `IdentifierTable` alone among the new stays.
  They are `ARC.cpp`, `BPF.cpp`, `Hexagon.cpp`, `Le64.cpp`, `NVPTX.cpp`,
  `SystemZ.cpp`, `VE.cpp` and `XCore.cpp` under `clang/lib/Basic/Targets`.
- Map 2 had the `AttributeCommonInfo` key in exactly 177 units.

The unchanged units tended to be cheaper. I joined the per-unit
`run.log` CPU seconds to the shard input paths, summing discovery,
check, rediscovery and plan. The coordinator's read step is excluded.
These figures measure work on units with unchanged output. Actual
wall time saved depends on which steps can be skipped and on scheduling.

| Turn | Round | Unchanged units | Worker CPU seconds on unchanged units | Total worker CPU seconds | Share |
|---|---:|---:|---:|---:|---:|
| 4 | 2 | 51 | 188.7 | 5,776.6 | 3.27% |
| 4 | 3 | 179 | 1,426.1 | 5,796.6 | 24.60% |
| 5 | 2 | 51 | 188.3 | 5,982.9 | 3.15% |
| 5 | 3 | 179 | 1,415.4 | 5,771.1 | 24.53% |
