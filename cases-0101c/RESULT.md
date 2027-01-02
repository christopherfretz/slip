small cases at 99504f01a8354b1015f8892a7a0f195381b843c0 (front end 4e74e6cc819491efd8b818cfc5848adcfd3066a4), GCC 13.3.0, glibc 2.41: run 148 of 148; published 139, list 8, TIMEOUT 0, WRONG IMAGE 0; against the last table: equal 147, newly published 1 (p48k), published there and not now 0 (none), other differences 0 (of them expected.tsv differs: 0); the p48 five: published 5 of 5; users on both sides: item y, published after the stay y; counting script: files 171, errors 0, words it does not know 3 (macro_local, macro_local_user, macro_locals_split)

139 published and 8 lists make 147; the 148th case is `p47b`, which ends with exit 0 and nothing to publish, as in the last table. The last table is `cases-0101b/RESULT.md`.

## Rows that differ from the last table

| case | exit | patch lines | judgments | first item | last table | now | vs last table | `expected.tsv` |
|---|---|---|---|---|---|---|---|---|
| `p48k` | 0 | 19 | 1 | none | CHANGED | **GONE** | newly published; there no patch, `sema_undeclared_var_use` | expected: same |

That is the only one. No case that published there fails now, no image is wrong, and no case ran into the time limit. The other 147 rows also have the same patch length, the same number of judgments and the same kinds of step as there, not only within the tolerance. All 148 rows end as the checkout's `tests/acceptance/real/expected.tsv` says, the first item and the kind of its first step included.

Lists, all as in the last table: SAME `p52`, `p52c`, `p83`, `p38`, `p38c`; CHANGED `p72`, `p33`, `p33c`.

## Part 2: file-local declarations that a read-only macro writes

| case | exit | patch lines | judgments | first item | moved | image |
|---|---|---|---|---|---|---|
| `p48` | 0 | 24 | 1 | none | 3 of 3 | accepted, same exit code and output |
| `p48b` | 0 | 24 | 1 | none | 2 of 2 | accepted, same exit code and output |
| `p48d` | 0 | 24 | 1 | none | 3 of 3 | accepted, same exit code and output |
| `p48j` | 0 | 27 | 1 | none | 4 of 4 | accepted, same exit code and output |
| `p48k` | 0 | 19 | 1 | none | 1 of 4 | accepted, same exit code and output |

All five publish. In `p48k` the steps file keeps the class; the two declarations of the macro now stay with it (rule `S7:macro_local`).

`p48k` in a copy with one change, a second function of the moving namespace that uses the macro's second macro and is not in the steps file:

| run | exit | patch lines | judgments | items | first item | image |
|---|---|---|---|---|---|---|
| steps file as it was | 1 | 0 | 1 | 1 | `gap spelling (macro_locals_split)` a call of a read-only macro has users that stay and users that are to move; step y: stay / 1 | nothing published |
| with the proposed `stay` line added | 0 | 19 | 1 | 0 | none | accepted, same exit code and output |

The proposed step has the kind `stay`, names the second function and is marked as a workaround.

## Part 3: the counting script

- Files read, each in a call of its own: 171. `summary.json` 150 (148 cases and the two runs of the copy); `conflicts.json` 9; `conflicts.judgment-*.json` 12.
- Tracebacks: none. Fixed error texts: none. Every call ended with exit 0.
- Lines with `other` above 0: six.

| line as printed | file | case |
|---|---|---|
| `census by_rule S7:other 2` | `summary.json` | `p48k` |
| `census by_rule S7:other 3` | `summary.json` | the copy of `p48k`, first run |
| `census by_rule S7:other 2` | `summary.json` | the copy, with the `stay` |
| `judged_control stop other 1` | `summary.json` | the copy, first run |
| `conflicts kind other 1` | `conflicts.json` | the copy, first run |
| `conflicts kind other 1` | `conflicts.judgment-1.json` | the copy, first run |

| the tool's word | field | cases | ids |
|---|---|---|---|
| `macro_local` | `by_rule` of the census, as `S7:macro_local` | 1, and both runs of the copy | `p48k` |
| `macro_local_user` | `by_rule` of the census, as `S7:macro_local_user` | the copy only, first run | the copy of `p48k` |
| `macro_locals_split` | `kind` of an item, and `stop` of the judged control | the copy only, first run | the copy of `p48k` |

- In the first run of the copy, `S7:other 3` is two of `macro_local` and one of `macro_local_user` in one line.
- The step `rerun` is in the script's list. It occurs in `p83`, as the first step of the first item, but has no line to paste there, and the script counts only steps with a line: so it is not printed, and not under `other` either.
- The two words that the last table reported as unknown are known now: `p52` and `p52c` have no `other`.
- The script ran under Python 3.13; 3.6 was not tried.

## How it was run

- The commit is not on main: it is the branch of WP-1123 with main at `42e0360fae7c19b3b9a1aa762d01a0f09475e6f0` merged in, and the trees differ.
- Options, standards and flags as in the last table, with three judgment rounds; `p34c` at C++17, as there. Boost is 1.83 from the distribution; no case was skipped for it.
- Every published image (139) was applied to a copy and every unit given to `g++ -fsyntax-only` at the case's standard: none rejected. 132 of them link and were built and run before and after: same exit code and output. The other 7 do not link before the edit either, so only their syntax was checked: `p31c`, `p41`, `p41b`, `p41c`, `p48i`, `p80`, `p81`.
- Only 3 of the 132 programs print anything; for the rest the run compares the exit code alone.
- Verdict words: as in the last table.
- machine: AMD EPYC 9555P 64-Core Processor, 8 CPUs; first build 4.8 minutes; the 148 cases in 2.3 minutes, 4 at a time; the longest case 27 s.

# The table

`first item` is that of `out/rounds/conflicts.txt`; `step y: stay / 1` means it proposes one line, of the kind `stay`. Quoted names are left out. `=`: same exit, same first item, patch lines within 2.

## B15

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p57` | 0 | 17 | 1 | none | GONE | **GONE** | = |
| `p57b` | 0 | 16 | 1 | none | SAME | SAME | = |
| `p57c` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p57d` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p57e` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p57f` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p57g` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p47g` | 0 | 25 | 1 | none | GONE | **GONE** | = |

## B4

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p73` | 0 | 13 | 1 | none | GONE | **GONE** | = |
| `p73b` | 0 | 13 | 1 | none | SAME | SAME | = |
| `p73c` | 0 | 13 | 1 | none | GONE | **GONE** | = |
| `p73d` | 0 | 13 | 1 | none | SAME | SAME | = |
| `p73e` | 0 | 13 | 1 | none | GONE | **GONE** | = |

## B5

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p75` | 0 | 17 | 1 | none | GONE | **GONE** | = |
| `p75b` | 0 | 14 | 1 | none | GONE | **GONE** | = |
| `p75c` | 0 | 16 | 1 | none | GONE | **GONE** | = |

## B3

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p82` | 0 | 11 | 1 | none | GONE | **GONE** | = |
| `p82b` | 0 | 11 | 1 | none | SAME | SAME | = |
| `p80` | 0 | 20 | 1 | none | SAME | SAME | = |
| `p46` | 0 | 11 | 1 | none | GONE | **GONE** | = |
| `p46b` | 0 | 11 | 1 | none | GONE | **GONE** | = |
| `p46c` | 0 | 11 | 1 | none | SAME | SAME | = |
| `p46d` | 0 | 11 | 1 | none | SAME | SAME | = |
| `p46e` | 0 | 10 | 1 | none | GONE | **GONE** | = |
| `p46f` | 0 | 11 | 1 | none | GONE | **GONE** | = |
| `p48l` | 0 | 8 | 1 | none | GONE | **GONE** | = |
| `p41c` | 0 | 34 | 1 | none | GONE | **GONE** | = |

## B17

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p81` | 0 | 27 | 1 | none | SAME | SAME | = |
| `p50` | 0 | 19 | 1 | none | GONE | **GONE** | = |
| `p50b` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p50c` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p36h` | 0 | 19 | 1 | none | GONE | **GONE** | = |

## B16

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p52` | 1 | 0 | 2 | `gap spelling (sema_no_member)` no member named '…' in namespace '…'; step y: stay / 1; 3 items | SAME | SAME | = |
| `p52b` | 0 | 21 | 1 | none | SAME | SAME | = |
| `p52c` | 1 | 0 | 2 | `gap spelling (sema_no_member)` no member named '…' in namespace '…'; step y: stay / 1; 3 items | SAME | SAME | = |

## C1

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p83` | 1 | 0 | 2 | `conflict collision/binding (denotes_other)` the name is bound to another entity; step y: rename, stay / 2; 2 items | SAME | SAME | = |
| `p83b` | 0 | 20 | 1 | none | SAME | SAME | = |

## B8

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p72` | 1 | 0 | 1 | `gap proof (digest_different)` the outcome digest is different: 3 live row(s) are not equal, first function '…'; step y: stay / 1 | CHANGED | **CHANGED** | = |
| `p72b` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p72c` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p72d` | 0 | 15 | 1 | none | GONE | **GONE** | = |

## B7

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p76` | 0 | 12 | 1 | none | GONE | **GONE** | = |
| `p76b` | 0 | 12 | 1 | none | SAME | SAME | = |

## B6

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p74` | 0 | 11 | 1 | none | GONE | **GONE** | = |
| `p74b` | 0 | 13 | 1 | none | GONE | **GONE** | = |

## B18 / B19

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p43` | 0 | 21 | 2 | none | GONE | **GONE** | = |
| `p43b` | 0 | 18 | 1 | none | SAME | SAME | = |
| `p43c` | 0 | 19 | 1 | none | SAME | SAME | = |
| `p43e` | 0 | 21 | 1 | none | SAME | SAME | = |
| `p43f` | 0 | 40 | 1 | none | GONE | **GONE** | = |
| `p43g` | 0 | 40 | 1 | none | GONE | **GONE** | = |

## B20 / B22

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p53` | 0 | 11 | 2 | none | GONE | **GONE** | = |
| `p53b` | 0 | 11 | 1 | none | SAME | SAME | = |
| `p37` | 0 | 12 | 2 | none | GONE | **GONE** | = |
| `p37c` | 0 | 16 | 1 | none | SAME | SAME | = |

## B23

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p84` | 0 | 22 | 2 | none | SAME | SAME | = |

## B9

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p41` | 0 | 21 | 1 | none | GONE | **GONE** | = |
| `p41b` | 0 | 21 | 1 | none | SAME | SAME | = |

## B10

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p47` | 0 | 26 | 1 | none | GONE | **GONE** | = |
| `p47b` | 0 | 0 | 1 | none | SAME | SAME | = |
| `p47c` | 0 | 26 | 1 | none | GONE | **GONE** | = |
| `p47d` | 0 | 26 | 1 | none | SAME | SAME | = |
| `p47e` | 0 | 19 | 1 | none | GONE | **GONE** | = |
| `p47f` | 0 | 33 | 1 | none | GONE | **GONE** | = |
| `p30` | 0 | 17 | 1 | none | GONE | **GONE** | = |

## B11

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p48` | 0 | 24 | 1 | none | GONE | **GONE** | = |
| `p48b` | 0 | 24 | 1 | none | GONE | **GONE** | = |
| `p48c` | 0 | 24 | 1 | none | SAME | SAME | = |
| `p48d` | 0 | 24 | 1 | none | GONE | **GONE** | = |
| `p48e` | 0 | 24 | 1 | none | SAME | SAME | = |
| `p48f` | 0 | 25 | 1 | none | SAME | SAME | = |
| `p48g` | 0 | 25 | 1 | none | SAME | SAME | = |
| `p48j` | 0 | 27 | 1 | none | GONE | **GONE** | = |
| `p48k` | 0 | 19 | 1 | none | CHANGED | **GONE** | newly published; there no patch, `sema_undeclared_var_use` |

## B12

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p48h` | 0 | 20 | 1 | none | GONE | **GONE** | = |
| `p48i` | 0 | 19 | 1 | none | GONE | **GONE** | = |

## B14

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p35` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p35b` | 0 | 14 | 1 | none | SAME | SAME | = |

## B1

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p42` | 0 | 20 | 2 | none | SAME | SAME | = |
| `p44` | 0 | 13 | 2 | none | SAME | SAME | = |
| `p51` | 0 | 22 | 1 | none | SAME | SAME | = |
| `p58` | 0 | 23 | 2 | none | SAME | SAME | = |

## B2

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p45` | 0 | 13 | 1 | none | GONE | **GONE** | = |
| `p45b` | 0 | 13 | 1 | none | SAME | SAME | = |
| `p45c` | 0 | 13 | 1 | none | SAME | SAME | = |
| `p45d` | 0 | 12 | 1 | none | SAME | SAME | = |
| `p45e` | 0 | 13 | 1 | none | SAME | SAME | = |
| `p45f` | 0 | 13 | 1 | none | SAME | SAME | = |
| `p45g` | 0 | 11 | 1 | none | SAME | SAME | = |
| `p39` | 0 | 11 | 1 | none | GONE | **GONE** | = |
| `p39b` | 0 | 11 | 1 | none | GONE | **GONE** | = |
| `p39c` | 0 | 11 | 1 | none | SAME | SAME | = |

## OPEN

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p49` | 0 | 34 | 1 | none | SAME | SAME | = |
| `p49b` | 0 | 37 | 1 | none | SAME | SAME | = |
| `p54` | 0 | 23 | 1 | none | SAME | SAME | = |
| `p56` | 0 | 16 | 1 | none | SAME | SAME | = |
| `p58b` | 0 | 21 | 2 | none | SAME | SAME | = |
| `p59` | 0 | 12 | 1 | none | SAME | SAME | = |
| `p59b` | 0 | 24 | 1 | none | SAME | SAME | = |

## LIST

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p70` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p70b` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p70c` | 0 | 22 | 1 | none | GONE | **GONE** | = |
| `p71` | 0 | 17 | 1 | none | SAME | SAME | = |
| `p71b` | 0 | 17 | 1 | none | GONE | **GONE** | = |
| `p38` | 1 | 0 | 1 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class, stay / 2 | SAME | SAME | = |
| `p38b` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p38c` | 1 | 0 | 1 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class, stay / 2 | SAME | SAME | = |
| `p40` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p40b` | 0 | 14 | 1 | none | SAME | SAME | = |

## other

| case | exit | patch lines | judgments | first item | last table | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p30b` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p30c` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p30d` | 0 | 16 | 1 | none | GONE | **GONE** | = |
| `p30e` | 0 | 16 | 1 | none | GONE | **GONE** | = |
| `p30g` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p31` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p31a` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p31c` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p31d` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p31e` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p31n` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p32` | 0 | 20 | 1 | none | GONE | **GONE** | = |
| `p32b` | 0 | 20 | 1 | none | SAME | SAME | = |
| `p32c` | 0 | 16 | 1 | none | GONE | **GONE** | = |
| `p32d` | 0 | 20 | 1 | none | SAME | SAME | = |
| `p33` | 1 | 0 | 1 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class / 1 | CHANGED | **CHANGED** | = |
| `p33b` | 0 | 18 | 1 | none | SAME | SAME | = |
| `p33c` | 1 | 0 | 1 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class / 1 | CHANGED | **CHANGED** | = |
| `p34` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p34b` | 0 | 13 | 1 | none | SAME | SAME | = |
| `p34c` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p34d` | 0 | 11 | 1 | none | SAME | SAME | = |
| `p34e` | 0 | 11 | 1 | none | SAME | SAME | = |
| `p34f` | 0 | 11 | 1 | none | SAME | SAME | = |
| `p34g` | 0 | 11 | 1 | none | SAME | SAME | = |
| `p36` | 0 | 14 | 2 | none | SAME | SAME | = |
| `p36b` | 0 | 12 | 1 | none | SAME | SAME | = |
| `p36c` | 0 | 16 | 1 | none | SAME | SAME | = |
| `p36d` | 0 | 16 | 1 | none | SAME | SAME | = |
| `p36e` | 0 | 15 | 2 | none | SAME | SAME | = |
| `p36f` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p36g` | 0 | 20 | 2 | none | SAME | SAME | = |
| `p36i` | 0 | 14 | 2 | none | SAME | SAME | = |
| `p36j` | 0 | 14 | 2 | none | SAME | SAME | = |
| `p36k` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p36l` | 0 | 13 | 2 | none | SAME | SAME | = |
| `p36m` | 0 | 12 | 1 | none | SAME | SAME | = |
| `p37b` | 0 | 12 | 1 | none | SAME | SAME | = |
| `p51b` | 0 | 22 | 1 | none | SAME | SAME | = |
