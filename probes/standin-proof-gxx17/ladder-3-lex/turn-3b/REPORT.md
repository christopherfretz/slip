tool: 97592faf4dd4770f1376b76501fbe1a0dba4e119 + unreviewed 620 / 618 / 619 / 616

# Turn 3b — coordinator memory between maps

**The largest holder at 168 units was the collection of judge offers.**
Four allocation sites in `judge_sites.rs` held 285,849,479 bytes just
before the pre-image map, 63.9% of the 447,683,531-byte net increase
in live allocations after placement hazards. All four had reached those
sizes by the end of reader collection. The 356-unit turn has RSS samples
and shard counters only. Its per-site heap sizes remain unknown.

## Where the bytes went

[The 12 largest sites](sites.tsv) are ranked by live bytes just before
the pre-image map. Each row gives the innermost Slip function and source
line in the original tool, live bytes at four points, both deltas and the
final block count. The 12 sites held 79.6% of the final live bytes.

| Allocation in the coordinator | End of map.1 | After hazards | After collection | Before pre-image |
|---|---:|---:|---:|---:|
| Offers::add, nested map nodes | 0 | 0 | 145,212,600 | 145,212,600 |
| decode, candidate vectors | 0 | 0 | 96,626,944 | 96,626,944 |
| read_site, file paths | 0 | 0 | 30,921,440 | 30,921,440 |
| Survey::observe, units | 27,215,192 | 27,215,192 | 27,215,192 | 27,215,192 |
| record_proposals, expected subjects | 0 | 0 | 24,276,896 | 24,276,896 |
| decode, replacement text (rank 10) | 0 | 0 | 13,088,495 | 13,088,495 |
| **All live allocations** | **116,813,954** | **97,186,407** | **515,122,302** | **544,869,938** |
| Resident bytes | 242,290,688 | 242,294,784 | 611,266,560 | 704,401,408 |
| Resident less live | 125,476,734 | 145,108,377 | 96,144,258 | 159,531,470 |

At `migrate_run.rs:1064` the coordinator reads each reader's judge
offers into `Offers::by_site`, a `BTreeMap<Site, BTreeMap<Digest, Offer>>`.
The outer key is the physical site. Each reader's value owns another
site with a file path, a vector of candidates and any replacement text.
The insertion at `judge_sites.rs:309` accounts for the map nodes.
There were 377,449 live candidate buffers (256 bytes each), 377,449
path buffers and 667,959 replacement buffers. These four rows count
only the indicated sites, excluding allocations such as cloned outer
keys charged to other lines. The projection borrows the offers at
`migrate_run.rs:1265` and receives them again at line 1321.

Of the net increase after hazards, 417,935,895 bytes appeared during
collection and 29,747,636 more before the next map. The hazard cut
sets at rank 8 and the survey units at rank 4 were already live at
map end. Neither grew across these snapshots.

## What scales

**No individual site has to be quadratic in reader count.** The two
inputs contain different libraries. The earlier uninstrumented RSS
increases of roughly 0.42 and 8.2 GiB differ by about 19.5 times.
Squaring the reader ratio gives only 4.49 times, or 1.89 GiB from
0.42 GiB. The [stored map.1 counters](counts.tsv) give a more direct
measure of the work represented by each reader.

| Quantity summed over map.1 readers | Format, 168 | Lex, 356 | Ratio |
|---|---:|---:|---:|
| Input file occurrences | 73,223 | 180,779 | 2.47 |
| Requalification rows | 25,723,172 | 76,306,838 | 2.97 |
| Requalification sites | 548,425 | 9,855,658 | 17.97 |
| Keeps | 375,742 | 6,513,702 | 17.34 |

The site counter sums `sites.len()` in
`slip_refactor/src/relocate/requalify/mod.rs:269` across readers.
A shared site can occur many times. Only some sites yield accepted
offers. As a scale check, constant RSS growth per site occurrence
would turn 0.42 GiB into 7.55 GiB. Another 9% per occurrence would
cover the observed rise. This makes the per-reader offers and their
owned buffers the leading hypothesis for Lex. It does not establish
Lex offer counts, a complexity law or a regression in any particular
change. The earlier RSS comparison uses the previous Format binary
and [Lex turn 3](../turn-3/REPORT.md). Both columns of the counter
table use turn 3 code, with instrumentation on Format only.

## Measurement and limits

The 168-unit run used the [turn 3 source and Kiln pin](../turn-3/REPORT.md)
with a local, uncommitted profiling feature, release optimization and
frame pointers. A test of heaptrack propagated its preload to children.
The counting Rust global allocator instead activated only for the
migration coordinator. Workers used the system allocator. A separate
check observed 8,000,000 bytes, 16,000,000 after resize, then release.
The counter tracks requested bytes still allocated, including unused
vector capacity. A successful resize charges the new allocation site.
Up to 20 frames were symbolized with inline information and grouped by
the innermost Slip function and line. The trace table did not fill.
670 final live bytes lacked a Slip frame and remain in the totals.

[Snapshot totals](snapshots.tsv) use coordinator VmRSS from the same
step as each counter dump. The points were the return of the plan map,
completion of the placement hazard report, completion of the per-reader
loop and entry to the first pre-image pool call. The last point was
taken before dispatch. RSS less live includes allocator slack, code,
stacks, other mappings and instrumentation, including 26,188,320 bytes
of allocation headers at the last point. It cannot isolate allocator
retention. The four-slot run kept the 9G budget and memory guard.
It stopped as intended after 672.53 s (2,656.67 CPU s including children),
with 168 plan shards, zero pre-image jobs and no judgment or image build.
The input check matched and all slots returned.

**Lex could not reuse map.1.** The existing store holds the 356 shards,
but the plan creates fresh scratch space and schedules every selected
reader through `run_plan_map` and `pool::run_with`. The previous peaks
guide admission. Collection also needs side files such as `.sites`,
`.written` and `.refused` in that scratch directory
(`migrate_run.rs:1056–1090`). Line 1186 removes it. The saved scratch
directory is empty. No Lex run was started.
