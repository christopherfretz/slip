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

## Result

The run published [a 14-file patch](final.patch) with `refusal_free`
after 22 judgments on 10 plans. **57 of 861 owned entities moved**.
The patch is 21,196 bytes, SHA-256
`fda645e3c0b6e0f3adcd8780b15ba8bd1c0b9ef204b432bda48a52a4d10f7188`.
The [log](migrate.log) counts the final control cycle. The
[summary extract](result.json) and round files cover the whole run.
The measured revision has the same product code as the later proof
head `735c2fd66b14`, according to the branch maintainer.

Proposed owned movers by plan were **861 → 857 → 819 → 817 → 816 →
815 → 814 → 775 → 774 → 57**. I subtracted each plan's owned stay keys
from the 861 owned keys in the final census and mover list.

| Cause | Run 2 | [Main reference](https://github.com/christopherfretz/slip/blob/15f4ae08c8427cc42f09acc651fc77a413f97165/probes/standin-gxx17/REPORT.md) |
|---|---:|---:|
| Inputs | 717 | 728 |
| File | 33 | 37 |
| S7 | 34 | 33 |
| Reach | 7 | 0 |
| Finding | 5 | 3 |
| Diagnostic | 3 | 2 |
| Physical friend | 2 | 2 |
| Emitted | 1 | 0 |
| Ownership merge | 1 | 1 |
| Unnamed view | 1 | 0 |
| **Total** | **804** | **806** |

## Wide steps

Neither the invalid comparison of two SourceLocation values nor the
undeclared isOpenCLVersionContainedInMask helper appeared in the
diagnostic refutations. The remaining wide input step at judgment 20
still held 717 entities. One new leading cause, “expected a type”,
alone reached 535.

| Judgment and step | Refusal | Readers contributing keys | Distinct entities | Exclusive to class |
|---|---|---:|---:|---:|
| 14 file | Changed finding | 12 | 30 | 30 |
| 14 file | expected a type | 2 | 3 | 3 |
| 20 inputs | expected a type | 24 | 535 | 134 |
| 20 inputs | Changed finding | 51 | 509 | 29 |
| 20 inputs | no template named OSTargetInfo | 7 | 430 | 71 |
| 20 inputs | no type named Severity in namespace clang::diag | 1 | 205 | 1 |
| 20 inputs | GCC changed string constants in CharInfoTest and DarwinSDKInfoTest | 2 | 53 | 2 |

Both judgments refused 85 readers. At judgment 14 just 14 had movers
in their own files. At judgment 20 all 85 contributed. I joined the
survey member keys to the main file or recorded input paths, intersected
with the plan's movers and checked each reader's held count and both
complete unions. Shared headers contribute to multiple classes.

### Three most frequent finding locations at each wide step

I counted distinct finding readers per file and line, then replayed
one stored key at each location with `slip units --fields --diff`.
Each first differing canonical field was a `DeclRefExpr` count followed
by declaration keys. The expressions still name the same operation
on each side. The sets of names available to lookup grow. A larger
set alone does not show a change to the selected overload.

| LLVM header and line | Source → image expression | J14 readers, source → image keys | J20 readers, source → image keys |
|---|---|---|---|
| Support/raw_ostream.h:427 | `OS << Value` → `OS << Value` | 44, 2 → 29 | 36, 2 → 28 |
| Support/raw_ostream.h:789 | `OS << *O` → `OS << *O` | 44, 4 → 31 | 36, 4 → 30 |
| Support/Error.h:1289 | `raw_string_ostream(Buffer) << format(Fmt, Vals...)` → same | 40, 6 → 33 | 33, 6 → 32 |

## Final readers and independent build

[All 104 reader shards](readers.tsv) gave five decided by records alone
(an upper bound), 99 accepted with equal undecided rows, zero accepted
only by comparison and zero held. The 99 had 139,588 equal derived
undecided rows, led by type_traits (92,145), tuple (16,572) and
bits/stl_pair.h (7,068). Of 96 unchanged readers, 94 have equal
undecided findings. The summary excludes these from its undecided
count and reports 99/5/0/0. GCC compared eight, all equal. No pair by
order or differing row was needed. Of 1,744 names absent from the text
(`named_not_in_text`), none held a reader. Both earlier string
refusals ended unchanged. No held reader remained to exemplify.

Using the [run 1 copy and rebuild procedure](../run-1/REPORT.md#build-and-tests)
on a fresh copy, g++ 13 rebuilt all 104 objects. The three archives
and BasicTests linked. The list matched and [every result](proof.txt)
matched by name, with 81 passes, three skips and zero failures. **Wrong
by these checks in the BasicTests closure was zero.**

Migration took 4,026.96 seconds wall and 15,456.72 CPU seconds. The
comparison took 9.878 seconds (0.25% of wall) and 18.12 compiler CPU
seconds. Peak coordinator RSS was 2,144 MiB and the largest worker
recorded 1,247 MiB. Compiler samples peaked at 321 MiB individually
and 600 MiB combined. Minute samples of shared pool use peaked at
12.38 GiB. No OOM kills, remaining workers or compiler processes,
excess slots or lost slots were observed.

### Checks on attribution

The full judgment 14 refusal list had 58 finding, 25 diagnostic and
two changed-string readers. Of these, 46, 23 and two respectively had
no main-file key to hold. Judgment 20 had 51, 32 and two respectively.

For each of the six examples above, every source lookup key survived
in the image. All three locations acquired the same number of extra
keys at a given step. In particular, each source names the forwarding
`llvm::operator<<(OStream &&, const T &)` (key prefix `3bb7d0b61e`).
Each image names it and includes the additional key `0345da65ba`
among the new candidates. The enclosing functions are that forwarding
operator, `llvm::operator<<(raw_ostream &, const std::optional<T> &)`,
and `llvm::createStringError`, respectively. The key sets give evidence
of broader lookup, with no assertion that a different function ran.
