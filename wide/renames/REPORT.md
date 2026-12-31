all of clang renames, tool 6939326278fe, 64 CPUs: by slip rename 5 of 5 (refused: none; tool defects sidestepped: 454 readers in 5 renames); by hand 2 (Slip gaps: enumeration 2, namespace n); units that parse before -> after 1,240 -> 1,242 of 1,242; per rename wall 27.5 to 35.7 minutes, top process peak 0.04 GiB, all processes peak 60.28 GiB; patches 8, applied in order on the stand-in of wide/rerun they give tree a2ddd68dfeb1957b1157ed34795ce1bec2be6bbd

# Can Slip rename the names that clash?

**Yes, all of them that it takes, but no run was accepted by itself.** Slip found the places of the five names and of the
namespace `clang::format`, and proposed edits with which every unit still parses. Each run then ended `not_verified`, because its
judge did not accept a few readers. In each case Slip's own proposal (`--candidate-patch`) was applied. The enumerations
`clang::CallingConv` and `clang::SyncScope` cannot be renamed by the tool and were done by hand.

The 454 readers of the first line are the sum over the five runs; they are 172 different ones (42 of `format` and the same
130 of the others). The five names of the list took four of the runs; the fifth is the namespace.

**Two tool defects refuse the readers, and neither shows a wrong edit** (every listed finding has equal hashes before and after):

1. **One other finding beside the undecided substitutions** (all names except `format`). The rule for fresh names takes
   a reader only when all its findings are substitutions. The refused ones have one `kiln/spec-row-miss` more, which the
   other rule would waive. `isASCII` and `Module` lose the same 130 readers, and the 22 of `TargetOptions` are among them.
   Details: [refusals/spec-row-miss.md](refusals/spec-row-miss.md).
2. **`__has_attribute(format)`** (only `format`, 42 readers). The rule counts the name of an attribute in googletest's
   `gtest-port.h` as a use of the namespace. Details, with a program of one unit: [refusals/03-format.md](refusals/03-format.md).

**Not for a build with assertions as it is.** Eight places in code that no unit of this build parses still have an old
name ([LEFT.md](LEFT.md)). The next pass has the same configuration and does not meet them.

## How to apply

`patches/` has the renamed source, to be applied in the order of the numbers to the tree that `wide/make-wide.sh` makes
(paths from its root, `patch -p1`). [apply-all.sh](apply-all.sh) does it in a git repository of that tree; the tree id of the first line is
of `src/clang` and `build/tools/clang` without CMake files and `build/tools/clang/test`. [LOG.md](LOG.md) has one line for each patch.

| Patch | How |
|---|---|
| `00` | hand edit of the stand-in: `#include <cstdint>` in one header, for two units that the front end still refused |
| `01`, `02` | hand edit, Slip gap (enumerations): 134 places in 56 files and 52 in 4 |
| `03` to `07` | `slip rename`, tool defect sidestepped |

## The runs

| Rename | Exit, state | Places / files | Wall min | CPU min | Map s | Verify s | Top process GiB | Worker GiB | All GiB | Unchanged | Fresh-name rule | By outcome | NOT accepted | Unjudged, written | Left |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `03-format` | 1, `not_verified` | 128 / 89 | 30.2 | 1128 | 363 | 1444 | 0.04 | 2.86 | 36.38 | 1166 | 34 | 0 | 42 | 0 | 24 |
| `04-TargetOptions` | 1, `not_verified` | 217 / 69 | 35.7 | 1280 | 372 | 1765 | 0.04 | 3.14 | 40.56 | 675 | 545 | 0 | 22 | 0 | 2 |
| `05-isASCII` | 1, `not_verified` | 30 / 6 | 32.8 | 1552 | 367 | 1592 | 0.04 | 3.18 | 60.28 | 379 | 733 | 0 | 130 | 0 | 2 |
| `06-Module` | 1, `not_verified` | 1022 / 95 | 33.6 | 1595 | 373 | 1635 | 0.04 | 3.15 | 58.77 | 324 | 788 | 0 | 130 | 0 | 9 |
| `07-isDigit-isHexDigit` | 1, `not_verified` | 62 / 16 | 27.5 | 1336 | 368 | 1272 | 0.04 | 2.98 | 51.01 | 379 | 733 | 0 | 130 | 2 | 2 |

"Unchanged", "fresh-name rule", "by outcome" and "NOT accepted" are readers, of 1,242. Peaks are from samples every 5 seconds.
Wall and CPU are of the rename command, without `slip plan` (1 s).

`isDigit` and `isHexDigit` ran as one run (`--renames`, [digits.renames](digits.renames)), because five single runs did not fit in the time. For each name:

- `clang::isDigit -> isDigit_clang: accepted in 733 readers, refused in 130`; places 36, written unjudged 2, left 1.
- `clang::isHexDigit -> isHexDigit_clang: accepted in 733 readers, refused in 130`; places 24, written unjudged 0, left 1.

**Two names in one run against one name:**

| | Wall min | CPU min | All processes GiB |
|---|---:|---:|---:|
| `isASCII`, one name | 32.8 | 1552 | 60.28 |
| `Module`, one name | 33.6 | 1595 | 58.77 |
| **two names, one run** | 27.5 | 1336 | 51.01 |

`03` and `04` ran with `--memory 72G`, the others with `104G`. The tool reserves 3.5 times a unit's map peak, so the verify step had about 30
workers with 72G and 44 with 104G. The times of the two groups are therefore not comparable.

## Units that parse

| Tree | Units with errors |
|---|---:|
| as `wide/make-wide.sh` makes it (the front end of this tool; only the 6 units that the pass refused were asked) | 2 |
| after patch `00` | 0 |
| after `00` to `02` | 0 |
| after `00` to `07` | 0 |

The last three are `slip parse` with a new store over the 1,243 entries of the database, which are 1,242 units (one entry is there twice).
The pass over all of clang took 1,236 units with an older front end; this one takes 4 of its 6 refused units without an edit. So
the first line counts from 1,240 of 1,242, not from 1,236.

After `06` the tree was not parsed by a run of its own: the map step of `07` took all 1,242 units without an error.

## Every refusal

| Run | Readers not accepted | Page |
|---|---:|---|
| `03-format` | 42 | [03-format.md](refusals/03-format.md) |
| `04-TargetOptions` | 22 | [04-TargetOptions.md](refusals/04-TargetOptions.md) |
| `05-isASCII` | 130 | [05-isASCII.md](refusals/05-isASCII.md) |
| `06-Module` | 130 | [06-Module.md](refusals/06-Module.md) |
| `07-isDigit-isHexDigit` | 130 | [07-isDigit-isHexDigit.md](refusals/07-isDigit-isHexDigit.md) |

A shard lists the first 64 findings of a reader, and counts all of them by reason. So the counts by reason are of all
findings, and the kinds and the equal hashes are of the listed ones.

## Flags that differ from the 412-unit report

- No `--closed-world` in `slip plan`; that report used it for each rename.
- `--memory 72G` or `104G` and 64 job slots, against 9G and 4.
- `--candidate-patch` and `--relative-to` are new here, to keep the proposal of a refused run.
- `--kind namespace` works in this tool. The older one refused it, and `format` was renamed there by a script.
- `--renames` for the two digits' names. `--write-unjudged` applied to both, and there to `isDigit` only.
- `--free-in llvm` and `--write` are the same.

## Not done

- Nothing was compiled to objects, linked or tested. The checks are parses by the front end, and three syntax checks with GCC 13 for `LEFT.md`.
- `isDigit` and `isHexDigit` have no figures of their own.
- No tool with a cure for either defect was run.
- The places of `LEFT.md` were not edited.

Every figure is from one run.
