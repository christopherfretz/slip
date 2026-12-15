# Unix placement census repros

These reductions use Kiln `67235b9a0` and Slip `45c4eb5c7`.
Run `evidence/220-unix-placement/run.sh` from the Slip checkout with its
Kiln submodule initialized, the usual build dependencies and glibc development
headers. Each case parses one C++17 command, including the named header or
snippet, and queries Kiln at the declaration boundary before `int moved();`.
The allowlist probe sends the named inputs directly to placement to isolate
that API from macro neutrality. Slip derives the actual allowlist from
per-command neutrality receipts.

## WP-5317

Slice round 1 reports seven `fact` refusals in one Path.cpp observer
(`cbb43f63f2a8`) at Unix/Path.inc offsets 5053, 5054, 29394, 29477, 29478,
45640 and 45641. The first unwaived hazard is the inner chain at line 68.
Its `__GNU__`, `__MVS__` and implicit else arms are all skipped because the
outer `!defined(PATH_MAX)` is false. The reading command gets
`PATH_MAX = 4096` from the Linux limits header.

`path-skipped-alias` keeps these two skipped definitions and one later live
`PATH_MAX` use. Without the live use this reduction certifies. The A6 query
refuses with `ConditionalArmChangesScope`. Discovery returns A5 Unknown,
and the report identifies `MacroAlias` with no A6 receipt. The explicit
allowlist also refuses. Defining the alias target as a number before the
chain gives the same results. Replacing only the skipped alias RHS with
literal `1024` yields a Known(`PATH_MAX`) placement dependency and the
explicit allowlist probe certifies. The separate neutrality query still
returns `Unknown(SkippedDefine)` for `PATH_MAX` in the literal control.

An answer using observed configurations needs Kiln evidence for the
already-skipped enclosing path and must retain the refusal when a reading
command takes the fallback and its scope effect cannot be proven.

## WP-5318

Slice round 1 reports two `fact` refusals in one Program.cpp observer
(`13ba595c70f2`) at Unix/Program.inc offsets 10722 and 10723. The first
unwaived chain is the taken `#ifdef RLIMIT_RSS` at line 157.

`program-glibc` reproduces Known(`RLIMIT_RSS`) placement discovery, with
no A6 receipt for the taken arm, and `Unknown(MacroAlias)` in the separate
neutrality query. The queried platform macro expands to the enum token
`__RLIMIT_RSS`. With a directly supplied allowlist the same placement query
certifies. The header-free user enum control also returns
`Unknown(MacroAlias)` for `RLIMIT_RSS`. Its placement discovery classifies
the user-defined alias as Unknown. The numeric literal control gives
Known(`RLIMIT_RSS`) discovery and HeadNeutral neutrality. A producer proof
for the platform case must establish that the replacement terminates in a
non-scope token under the command's records.

Hub census provenance is `probes/220-census-slice-r2` at `0b05cd1b3`.
The exact offsets 5054, 29394, 45641 and 10723 also reproduce the same
unwaived hazards on the local ARM64 LLVM corpus commands.
