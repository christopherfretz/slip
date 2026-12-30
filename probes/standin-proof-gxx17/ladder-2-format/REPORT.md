rung 2 BasicTests+FormatTests: units 168, owned files 421; proposed 2392 of 2392; readers accepted 168 of 168; published y; builds y, links y, tests 1242 of 1245 (baseline 1242 passed, 0 failed, 3 skipped); turns 3; list after turn 1: conflicts 0, gaps 78 (by class: spelling 78); renames by Slip 4 (refused 0); hand edits 1 (places 91); tool defects sidestepped 2; gaps recorded 1; decided by records / digest / over the records 0/168/57; time of one pass 1564.90 s; peak: coordinating process 1.333 GiB, largest worker 1.231 GiB, total 3.633 GiB

The four Slip renames were inherited. No new rename succeeded. The
namespace request was unsupported (exit 2), with no semantic refusal
(exit 1). The hand-edit count covers the language collision. The two
tool defects are recorded separately. One was bypassed by that same
edit, the other by changing a single matcher. In all, there were two
new source commits touching 92 places.

## Scope

This measures Clang moving into the full LLVM namespace on LLVM 19.1.7
for aarch64. Slip main `59865355d8205ccd915785b157996ca5c20e3fea`
used Kiln `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`.
The supplied builds use g++ 13.3, libstdc++ 13, `-std=gnu++23` and
`-DNDEBUG`.

I followed the dependencies in CMake's generated Makefile2, matched the
objects to the compilation database and kept Clang units excluding host
TableGen tools. I cross-checked the selected objects against the archive
and test link commands, including the support unit built for TableGen.
This reproduced the original 104 readers exactly. No other test binary
builds the nine test objects specific to BasicTests. The smallest larger
target containing all 95 shared library units is FormatTests.
Its 159 readers plus the nine BasicTests-only objects give 168.
The 64 added readers comprise 33 test units, 21 in Format, five in
Rewrite and five in Tooling.

For ownership I ran the builds' dependency commands with `-M` and kept
paths under `src/clang/` and `build/tools/clang/`. The original 104
still select 283 source and 35 generated files. The union selects 386
source and the same 35 generated files. All generated inputs were
already built. The read-only LLVM dependencies remain outside the
migration database.

The input copy carries the four [previous renames](../up-front-21/REPORT.md).
Slip checked `TargetOptions`, `isASCII`, `isDigit` and `isHexDigit` with
the `_clang` suffix. The two writes in disabled assertions remain
unjudged. No stay was requested.

## Turn 1

Slip proposed all 2,393 owned declarations. It accepted 116 readers
and could not parse 52 in the proposed image. The digest accepted 111
as equal and five as equal in core, including 33 stringized-text rows.
Five of the 116 decisions overruled records. All 78 items came from the
same namespace collision. Their roots gave three views of it. No item
offered a step or a name-text waiver.

## Edit gap — rename a nested namespace

Moving `clang::format` into LLVM gives a namespace and an existing
function template the same name in the same scope. I needed Slip to
rename that namespace and its uses before moving the outer namespace.
On the original 168-reader plan with all 421 owned paths, the command

```bash
slip plan --closed-world --db "$db" --store "$store"
slip rename --from clang::format --to format_clang --kind namespace \
  --free-in llvm --write --plan "$plan" --store "$store" "${owned[@]}" --memory 9G
```

exited 2 with the following message.

```text
slip: `--kind`: `namespace` is not `function`, `variable` or `class`
```

This was an unsupported request. No rename reached semantic refusal.
I used a Python script for one separate source commit. It matched exact
namespace openings and reviewed qualifier sites in the owned files.
Reversing the identifier substitution reproduced the inputs byte for
byte. The edit changed 91 tokens in 80 files.

| Kind | Places |
|---|---:|
| Namespace openings | 79 |
| Qualified uses in using-declarations | 3 |
| Other qualified uses | 9 |
| Using-directives | 0 |
| Macros | 0 |
| Strings | 0 |

The LLVM function and its calls, comments, closing braces and test
string contents were untouched. The new identifier is `format_clang`.

## Tool defect — the list reports spelling gaps for a declaration collision

All 78 items have class `spelling`, label `gap` and no proposed step.
There were 77 instances of `sema_redefinition_different_kind` and one
`sema_unexpected_namespace_name`. The three roots report
`redefinition of 'format' as different kind of symbol`. They pair the
function template at `llvm/Support/Format.h:125` with namespace openings
in `clang/Format/Format.h:33`, `AffectedRangeManager.h:20` and
`Encoding.h:23`. The declaration order reverses for the last pair.
The downstream expression diagnostic is in `llvm/Support/Error.h:1289`.

Slip should group these under one declaration conflict naming both sides
and offer steps to resolve it. Instead 52 readers failed to parse the
proposed image. The single namespace edit above also bypassed the list
defect. There was no second source edit for it.

### Pre-pass detection

The kit's Part A census checks whether the original units parse. It
does not take a destination. I also ran `slip migrate survey` on the
unchanged turn 1 input, using the same closed-world plan, ownership,
steps and destination, and a separate store. All 168 readers parsed,
but `collisions.status` was `pending`. The survey listed members of
`clang::format` without naming the collision with `llvm::format`.
It would not have identified this issue before the pass.

### Ten-line reproduction

Read-only `dest.h`

```cpp
namespace llvm {
template<class T> int format(T x) { return int(x); }
}
```

Owned `src/a.cpp`

```cpp
#include "../dest.h"
namespace clang {
namespace format {
int answer() { return 42; }
}
}
int main() { return clang::format::answer() - llvm::format(42); }
```

The original compiled, linked and returned 0 with g++ 13.3. With one
GNU++23 reader, `-DNDEBUG`, an empty steps file and the migration
settings below, `clang` to `llvm` proposed 1 of 1 and exited 1. The
list gave zero conflicts, two spelling gaps, one unparsed reader and
no step. The root at `src/a.cpp:3:11` cites `dest.h:2:23` with
`redefinition of 'format' as different kind of symbol`. The second item
reports `reference to 'format' is ambiguous` in the call.

## Turn 2 and the second tool defect

The namespace edit cleared all 78 spelling gaps. All 168 readers parsed.
The digest accepted 167, including 56 decisions over the records.
The list had no conflicts and 63 proof gaps, all for
`MacroCallReconstructorTest.cpp`. There were 58 `Changed`, two `Added`,
two `DerivedIndeterminate` and one `Removed` item. None offered a step.
The single unknown digest had zero unknown rows and the following reason.

```text
source: the front end refuses the move of the plan: StayInUnnamedNamespace
```

### Reduction

The following four lines reproduce the same refusal with one reader,
one owned declaration, one proposed move, no declared stays and an
empty steps file. Place the first line in read-only `header.h` and the
remaining three in owned `src/a.cpp`.

```cpp
#define DEFINE(N) template<class T> int N(T x) {return x;}
#include "../header.h"
namespace clang { namespace { DEFINE(identity) } }
int main() { return 0; }
```

The original compiles. The pass exits 1 with one `proof/digest_unknown`
gap. Defining `int N(int x) {return x;}` in the same macro instead
publishes with an equal digest. A separate reduction using
`MATCHER_P(same, n, "") { return arg == n; }` in an unnamed namespace
under `clang`, with GoogleMock included, gives the same refusal without
a test body.

### Local workaround

I replaced one matcher definition at line 208 with a function returning
`::testing::Truly`. It captures the expected line by value and calls
the same `matchesTokens(actual, expected)` predicate. The unnamed
namespace and all 14 calls are unchanged. GoogleMock can describe a
failed predicate differently. This is one test-only edit in its own
commit. The replacement compiled with the supplied command. The small
`Truly` case with a test call published with an equal digest.

## Turn 3 and the published image

The single matcher definition replaced a macro that generated a class
template and a factory. The owned count fell by one. All 2,392
declarations moved, with zero aliases, stays or waivers. The pass
published on exit 0 with `refusal_free`. It accepted 163 readers as
equal and five as equal in core for 33 stringized-text rows. Of the
168 digest decisions, 57 overruled records. The final judgment had no
unknown digest or rejected reader.

| Records verdict | Equal | Equal in core | Different | Unknown |
|---|---:|---:|---:|---:|
| Accepted | 5 | 0 | 0 | 0 |
| Undecided | 104 | 5 | 0 | 0 |
| Refused | 54 | 0 | 0 | 0 |

Patch SHA-256 `dea7994e5de3e48a15063e12eb17cef4a239e12d83276be7055364e4a6e957a2`.
The patch applied with zero fuzz to a separate copy containing both
edits. It changed 364 files. All 368 files in the final overlay matched
the resulting tree byte for byte.

## Turns

| Turn | Proposed / owned | Accepted / readers | Conflicts | Gaps | Roots | Judgments | Seconds | Coordinator GiB | Worker GiB | Total GiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 2393/2393 | 116/168 | 0 | 78 | 3 | 2 | 1232.86 | 1.174 | 1.123 | 4.466 |
| 2 | 2393/2393 | 167/168 | 0 | 63 | 63 | 2 | 1560.88 | 1.241 | 1.132 | 4.170 |
| 3 | 2392/2392 | 168/168 | 0 | 0 | 0 | 2 | 1564.90 | 1.333 | 1.231 | 3.633 |

The headline time and peaks refer to the publishing pass. Across all
three turns, the largest simultaneous process total was 4.466 GiB
on turn 1. Peak shared pool usage was 10.389 GiB on turn 2.

## Build and tests

I compiled all 168 units from each tree with the supplied commands,
omitting the front-end-only GCC installation hint. The recorded archive
and link commands produced both binaries. The [test lists and outcomes
by name](tests.tsv) agree exactly, including the same three skips.

| Binary | Tree | Listed | Passed | Failed | Skipped |
|---|---|---:|---:|---:|---:|
| BasicTests | Unmoved | 84 | 81 | 0 | 3 |
| BasicTests | Published | 84 | 81 | 0 | 3 |
| FormatTests | Unmoved | 1161 | 1161 | 0 | 0 |
| FormatTests | Published | 1161 | 1161 | 0 | 0 |

## Method

Each pass used a fresh store, four job slots, a 9 GiB engine budget,
`--closed-world --placement-assumptions --judged-control`,
`--unlisted-readonly`, `--max-rounds 12` and `--outcome-digest only`.
No compiler comparison or spelling query was requested. The headline
counts decisions by records alone, then all digest decisions. The third
number is the subset where the digest overruled records.

[Memory samples](samples.tsv) give resident sizes at one-minute intervals.
Total is the sum of simultaneous process RSS values, which can count
shared pages more than once. Each peak is the maximum of its own column.
The last column gives shared pool usage less inactive file pages for
comparison with earlier runs. Pass times exclude the baseline, source
preparation, patch application, build, link and tests.

## Next larger closures

Each row adds the named target to the same 104 BasicTests units and
counts shared objects once.

| Target | Target alone | Shared with BasicTests | Union |
|---|---:|---:|---:|
| InstallAPITests | 213 | 95 | 222 |
| LexTests | 347 | 95 | 356 |
| ClangSupportTests | 457 | 95 | 466 |
