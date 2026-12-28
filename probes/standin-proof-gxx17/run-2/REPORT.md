# Run 2

UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip e2135e274d44a5d8ba212ae8bca024febcd77622, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
First merge + main; WITHOUT the second round of WP-862.

## Judgment records

[Completed judgments](judgments.json) give the positive verify shard
counts before any compiler refusals. Each counted shard has an OK
outcome and either a verified verdict or a mismatch with no unwaived
causes. Refutation groups count distinct readers. Issues with no reader
are separate. The first wall interval includes survey and planning.

I checked out the revision above in a separate worktree, updated Kiln
to the pinned revision and built a fresh release binary in its own
target directory. Both the new front end and GCC reported libstdc++ 13
(20250514). I ran the [smoke command](../REPORT.md#commands) with
`--judge-rounds 40`, a new store and no prior baseline, image or PCH.

At the first judgment the GCC wrapper had recorded 24 calls with `-S`
for eight distinct source files. Pool use was 5.59 GiB when the judgment
finished and peaked at 5.89 GiB in the minute samples through that point.
The coordinating process reached 716 MiB. No OOM kill was recorded.
