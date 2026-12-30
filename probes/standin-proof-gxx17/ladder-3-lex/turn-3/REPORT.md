tool: 97592faf4dd4770f1376b76501fbe1a0dba4e119 + unreviewed 620 / 618 / 619 / 616. Rung 3 BasicTests+LexTests, turn 3. Map 804.40 s, qualified survey first 16 in 314.35 s and all 356 in 2,058.36 s. Memory guard stopped the first pre-image map at 32 of 356 after 8,521.24 s overall. No judgment, list or publication. Build, link and tests unreached. Baseline 203 passed, 3 skipped. Minute RSS peaks 10.383 GiB coordinator, 1.361 GiB largest worker, 11.434 GiB simultaneous total.

The coordinator grew from **2.202 GiB to over 10 GiB between the two
maps**, before the first pre-image shard arrived. Its RSS was flat
from shard 10 through shard 32. Neither earlier Lex turn reached this
interval. These data cannot distinguish an effect of the larger input
from a change in the tool.

The stored first plan (`frozen-explain.1`) counted 5,177 movers and
569 stayers, 5,746 in all. These are provisional counts. The run
produced no summary, reader decisions, final proposal, conflict or
gap counts, or patch. The absence of a list gives no count of tool
defects. The [baseline test results](../tests.tsv) still apply.

## Turn 3 with the original call

tool: 97592faf4dd4770f1376b76501fbe1a0dba4e119 + unreviewed 620 / 618 / 619 / 616

I fast-forwarded the starting tool to main
`9286e8d3ca65135bdb8c93f89639d7a660207fdb`, then merged the
following heads locally, in order.

| Change | Head |
|---|---|
| 620 | `bf2e8ad08a52ebf35adf693af5f24a9bead1c48d` |
| 618 | `dc7f00c5fbfb708b7dc0f9c10b5e3ae4faa0716d` |
| 619 | `937351a1f66f8305e382d0964143eeec53953270` |
| 616 | `1b58166e137c48adac6339a1784e514ffa0579e1` |

The tree was `9ea516f94ce8248891b470cdb5493ceb0d9fadb0`. Kiln
remained at `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`.
Changes 618 and 619 overlapped in prose only. I kept both insertions
in the same paragraph of `spec/migrate.md`. The opening comment in
`unsearched_places.rs` retained both the publication restriction and
the condition about a function of the looked-up name.

I reverted the qualification at `Stmt.cpp:267`. All 914 owned files
then matched turn 1 byte for byte. I kept the four rename checks and
used a fresh store. The original unqualified call passed the map.
The counters and negative-cache experiment were absent from this tool.

| Phase | First shard s | First 16 s | All 356 s |
|---|---:|---:|---:|
| Map | 22.81 | 90.31 | 804.40 |
| Qualified survey | 24.49 | 314.35 | 2,058.36 |

All 356 survey jobs completed. The three longest worker times were
353.65 s in `UnsafeBufferUsage.cpp`, 323.59 s in `GtestMatchers.cpp`
and 321.23 s in `ASTMatchFinder.cpp`. This full database took 273.01 s
for `SemaExpr.cpp`. The [single-reader profile](../survey-profile.md) used
a different tool and placement population.

## Phase breakdown

tool: 97592faf4dd4770f1376b76501fbe1a0dba4e119 + unreviewed 620 / 618 / 619 / 616

Each row uses the stored map round number. Start and end are seconds
since the wrapper began. Gaps between rows include coordinator work.
The duration column comes from each phase's own clock.

| Map | Start s | End s | Duration s | Completed / scheduled |
|---|---:|---:|---:|---:|
| 0 | 0.84 | 805.24 | 804.40 | 356 / 356 |
| 4611686018427387904 | 819.43 | 1,006.00 | 186.57 | 356 / 356 |
| 4611686018427387905 | 1,006.07 | 1,175.04 | 168.97 | 356 / 356 |
| 4611686018427387906 | 1,175.18 | 1,213.07 | 37.89 | 83 / 83 |
| 2305843009213693952 (qualified survey) | 1,213.43 | 3,271.78 | 2,058.36 | 356 / 356 |
| 4611686018427387908 | 3,285.34 | 3,604.28 | 318.94 | 356 / 356 |
| 4611686018427387909 | 3,604.44 | 3,782.61 | 178.18 | 356 / 356 |
| 4611686018427387910 | 3,782.67 | 3,887.55 | 104.87 | 122 / 122 |
| 1 | 3,887.91 | 8,293.14 | 4,405.24 | 356 / 356 |
| 9223372036854775808 (first pre-image map) | 8,429.06 | 8,520.82 | 91.76 | 32 / 356 |

The guard saw shared pool memory less inactive file pages at 14.084
and 14.247 GiB on consecutive minute checks, exceeding the 14 GiB
threshold. It sent SIGTERM. The coordinator killed four children.
The wrapper returned 241, the kernel OOM kill count remained zero
and all job slots were returned. No retry was made.

## When the coordinator grew

tool: 97592faf4dd4770f1376b76501fbe1a0dba4e119 + unreviewed 620 / 618 / 619 / 616

These are coordinator RSS values in GiB from the roughly one-second
process log. I matched stored phase boundaries, basis and shard write
times to nearby samples. The last sample inside each completed map
avoids counting the following coordinator work. The Format column is
the original 168-reader final run on the earlier tool.

| Point | Lex turn 3 | Format |
|---|---:|---:|
| Qualified survey end | 0.461 | 0.211 |
| First basis written | 2.074 | 0.212 |
| End of map.1 | 2.202 | 0.213 |
| First sample after pre-image map start | 10.398 | 0.630 |
| Pre-image shard 1 | 10.381 | 0.630 |
| Pre-image shard 10 | 10.383 | 0.630 |
| Pre-image shard 20 | 10.383 | 0.630 |
| Pre-image shard 32 | 10.383 | 0.630 |
| Whole run, minute RSS maximum | 10.383 | 1.333 |
| Whole run, roughly one-second RSS maximum | 10.456 | 1.408 |
| Highest observed coordinator VmHWM | 10.473 | 1.486 |

From the first sample in the pre-image map through shard 32,
the change was −0.0045 GiB per ten shards. Measuring from the first
completed shard through shard 32 gives +0.0008 GiB per ten shards.
From shard 10 through shard 32 it was zero to six decimal places.

The sharpest one-second increase was 0.965 GiB between 3,274.48 and
3,275.49 s, just after the survey. The coordinator finished writing
`placement-hazards.0` at 3,277.24 s and the first basis at 3,285.33 s.
The largest sustained growth came after `map.1` ended at 8,293.14 s.
The coordinator reached 3.882 GiB at 8,312.59 s, just after finishing
`placement-hazards.1`. RSS then climbed to 10.048 GiB by 8,390.13 s
and peaked at 10.456 GiB before the pre-image map. No worker RSS was
present during that rise. The coordinator processes map outputs and
prepares the judgment in this interval. The samples cannot identify
the allocating function or the retained objects.

Turn 1 stopped before the qualified survey. Its highest observed
coordinator RSS was 0.249 GiB. Both attempts at turn 2 were stopped
at seven survey shards with peaks of 0.462 GiB. Neither provides a
same-size comparison at the first basis or later. The earlier Format
figure of 1.333 GiB used the same whole-pass, one-minute sampling
method as 10.383 GiB here. It was a sampled maximum.

[Minute samples](samples.tsv) cover the whole run. [Transition
samples](transitions.tsv) cover the end of the survey and the end of
the main map through termination. Total RSS sums simultaneous process
values and can double-count shared pages. The largest-worker VmHWM
is the largest high-water mark among workers alive at that sample.
