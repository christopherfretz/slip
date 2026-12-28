# Run 1

UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip e53a61659e2d372b467e7b94ac0325496fdfdfbc, Kiln 67e0dfad13bc271bf6a61fa66d3ef76cde30a7f9
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
First merge only: WITHOUT main (no front-end pin 4b3c3cae9c1e, no stays derived from the ledger, no #520) and WITHOUT the second round of WP-862. A command that no edit reaches can keep the old symbol.

## Progress

[Completed judgments](judgments.json) records the preliminary verify
verdicts. For each judgment I counted each reader with an OK outcome
and either a verified verdict or a mismatch with no unwaived causes.
The compiler comparison can still refuse such a reader. The group counts
describe distinct readers in the ladder's refutations. Issues with no
reader are separate.

The [smoke command](../REPORT.md#commands) ran again in a fresh output
directory and store with `--judge-rounds 40`. The first judgment used
5.16 GiB of shared pool memory at completion. The largest one-minute
sample through that judgment was 5.35 GiB. GCC received 24 invocations
with `-S` for eight distinct source files by then. Counts of invocations
are cumulative and include compiler probes. Wall intervals start at
launch or at the preceding judgment's round file.
