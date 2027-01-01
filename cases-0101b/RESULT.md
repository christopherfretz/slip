small cases at d5c5037305ba208306d0db209dd4f5503a3a2c39 (front end 4e74e6cc819491efd8b818cfc5848adcfd3066a4), GCC 13.3.0, glibc 2.41: run 148 of 148; GONE 56, still failing 5, published as before 83, CHANGED 4, NEW FAILURE 0, WRONG IMAGE 0, TIMEOUT 0; against the last table's B: equal 147, newly published 1 (p47g), published there and not now 0, other differences 0; the seven with the use inside: published 7 of 7; counting script: files 176, errors 0, words it does not know 2 (sema_template_implicit_instantiate_undefined, parse_expected_unqualified_id)

## Rows that differ from the last table's B

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p47g` | 0 | 25 | 1 | none | SAME | **GONE** | newly published; there no patch, `sema_undeclared_var_use` |

That is the only one. No case that published in B fails now, no image is wrong, and no case ran into the time limit. The other 147 rows also have the same patch length, the same judgments and the same number of moved entities as in B, not only within the tolerance.

Still failing, all as in B: `p52`, `p52c`, `p83`, `p38`, `p38c`; CHANGED, as in B: `p72`, `p48k`, `p33`, `p33c`.

## The seven with the use inside

Each in a copy with one change: the macro is used in a function of `legacy::proj`, which `main` calls.

| case | exit | patch lines | judgments | rows in `accepted_spelled_text` | image |
|---|---|---|---|---|---|
| `p57` | 0 | 27 | 1 | no | accepted, same exit code and output |
| `p57b` | 0 | 26 | 1 | no | accepted, same exit code and output |
| `p57c` | 0 | 25 | 1 | no | accepted, same exit code and output |
| `p57d` | 0 | 24 | 1 | no | accepted, same exit code and output |
| `p57e` | 0 | 24 | 1 | no | accepted, same exit code and output |
| `p57f` | 0 | 25 | 1 | no | accepted, same exit code and output |
| `p57g` | 0 | 25 | 1 | no | accepted, same exit code and output |

All seven publish; in the last table's note `p57`, `p57c`, `p57e`, `p57f` and `p57g` failed. That note does not say which namespace held the function, so the seven were run once more with it directly in `legacy`: the same exits, patch lengths and empty `accepted_spelled_text`, and the same image checks pass. These seven extra runs are in no count of the first line.

In part 1 the field has rows in two cases, one row each: `p72c` and `p72d`.

## The counting script

- Files read, each in a call of its own: 176. `summary.json` 155 (148 cases and the seven); `conflicts.json` 9; `conflicts.judgment-*.json` 12.
- The nine cases that publish nothing and end with exit 1 leave both kinds of conflicts file: one judgment file each in `p33`, `p33c`, `p38`, `p38c`, `p48k`, `p72`, two each in `p52`, `p52c`, `p83`. A case that publishes leaves neither, also when it took two judgments; nor does `p47b` (exit 0, nothing to publish).
- Tracebacks: none. Fixed error texts: none. Every call ended with exit 0.
- Lines with `other` above 0: one line, `conflicts kind other 2`, in all six conflicts files of `p52` and `p52c`. None from a summary.

| the tool's word (field `kind` of an item) | cases | ids |
|---|---|---|
| `sema_template_implicit_instantiate_undefined` | 2 | `p52`, `p52c` |
| `parse_expected_unqualified_id` | 2 | `p52`, `p52c` |

Both are the second and third items of a list whose first item, `sema_no_member`, the script knows. The script ran under Python 3.13; 3.6 was not tried.

## How it was run

- The commit is not on main: it is main at `1d422ed13dfa3e27a7fdeae06f3290f6dead7482` with WP-1113 merged on top, and the trees differ.
- Options, standards and flags as in the last table, with three judgment rounds. Boost is 1.83 from the distribution; no case was skipped for it.
- Every published image (138) was applied to a copy and every unit given to `g++ -fsyntax-only` at the case's standard: none rejected. 131 of them link and were built and run before and after: same exit code and output. The other 7 do not link before the edit either, so only their syntax was checked: `p31c`, `p41`, `p41b`, `p41c`, `p48i`, `p80`, `p81`.
- Only 3 of the 131 programs print anything; for the rest the run compares the exit code alone.
- Verdict words: as in the last table. `still failing` counts the SAME rows with exit 1; `published as before` counts the SAME rows with exit 0, `p47b` included.
- machine: AMD EPYC 9555P, 8 CPUs; build 5 minutes; the 148 cases in 2 minutes, 4 at a time; the longest case 26 s.

# The table

`first item` is that of `out/rounds/conflicts.txt`; `step y: stay / 1` means it proposes one line, of the kind `stay`. Quoted names are left out. `=`: same exit, same first item, patch lines within 2.

## B15

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p57` | 0 | 17 | 1 | none | GONE | **GONE** | = |
| `p57b` | 0 | 16 | 1 | none | SAME | SAME | = |
| `p57c` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p57d` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p57e` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p57f` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p57g` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p47g` | 0 | 25 | 1 | none | SAME | **GONE** | newly published; there no patch, `sema_undeclared_var_use` |

## B4

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p73` | 0 | 13 | 1 | none | GONE | **GONE** | = |
| `p73b` | 0 | 13 | 1 | none | SAME | SAME | = |
| `p73c` | 0 | 13 | 1 | none | GONE | **GONE** | = |
| `p73d` | 0 | 13 | 1 | none | SAME | SAME | = |
| `p73e` | 0 | 13 | 1 | none | GONE | **GONE** | = |

## B5

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p75` | 0 | 17 | 1 | none | GONE | **GONE** | = |
| `p75b` | 0 | 14 | 1 | none | GONE | **GONE** | = |
| `p75c` | 0 | 16 | 1 | none | GONE | **GONE** | = |

## B3

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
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

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p81` | 0 | 27 | 1 | none | SAME | SAME | = |
| `p50` | 0 | 19 | 1 | none | GONE | **GONE** | = |
| `p50b` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p50c` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p36h` | 0 | 19 | 1 | none | GONE | **GONE** | = |

## B16

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p52` | 1 | 0 | 2 | `gap spelling (sema_no_member)` no member named '…' in namespace '…'; step y: stay / 1; 3 items | SAME | SAME | = |
| `p52b` | 0 | 21 | 1 | none | SAME | SAME | = |
| `p52c` | 1 | 0 | 2 | `gap spelling (sema_no_member)` no member named '…' in namespace '…'; step y: stay / 1; 3 items | SAME | SAME | = |

## C1

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p83` | 1 | 0 | 2 | `conflict collision/binding (denotes_other)` the name is bound to another entity; step y: rename, stay / 2; 2 items | SAME | SAME | = |
| `p83b` | 0 | 20 | 1 | none | SAME | SAME | = |

## B8

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p72` | 1 | 0 | 1 | `gap proof (digest_different)` the outcome digest is different: 3 live row(s) are not equal, first function '…'; step y: stay / 1 | CHANGED | **CHANGED** | = |
| `p72b` | 0 | 14 | 1 | none | SAME | SAME | = |
| `p72c` | 0 | 15 | 1 | none | SAME | SAME | = |
| `p72d` | 0 | 15 | 1 | none | GONE | **GONE** | = |

## B7

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p76` | 0 | 12 | 1 | none | GONE | **GONE** | = |
| `p76b` | 0 | 12 | 1 | none | SAME | SAME | = |

## B6

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p74` | 0 | 11 | 1 | none | GONE | **GONE** | = |
| `p74b` | 0 | 13 | 1 | none | GONE | **GONE** | = |

## B18 / B19

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p43` | 0 | 21 | 2 | none | GONE | **GONE** | = |
| `p43b` | 0 | 18 | 1 | none | SAME | SAME | = |
| `p43c` | 0 | 19 | 1 | none | SAME | SAME | = |
| `p43e` | 0 | 21 | 1 | none | SAME | SAME | = |
| `p43f` | 0 | 40 | 1 | none | GONE | **GONE** | = |
| `p43g` | 0 | 40 | 1 | none | GONE | **GONE** | = |

## B20 / B22

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p53` | 0 | 11 | 2 | none | GONE | **GONE** | = |
| `p53b` | 0 | 11 | 1 | none | SAME | SAME | = |
| `p37` | 0 | 12 | 2 | none | GONE | **GONE** | = |
| `p37c` | 0 | 16 | 1 | none | SAME | SAME | = |

## B23

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p84` | 0 | 22 | 2 | none | SAME | SAME | = |

## B9

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p41` | 0 | 21 | 1 | none | GONE | **GONE** | = |
| `p41b` | 0 | 21 | 1 | none | SAME | SAME | = |

## B10

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p47` | 0 | 26 | 1 | none | GONE | **GONE** | = |
| `p47b` | 0 | 0 | 1 | none | SAME | SAME | = |
| `p47c` | 0 | 26 | 1 | none | GONE | **GONE** | = |
| `p47d` | 0 | 26 | 1 | none | SAME | SAME | = |
| `p47e` | 0 | 19 | 1 | none | GONE | **GONE** | = |
| `p47f` | 0 | 33 | 1 | none | GONE | **GONE** | = |
| `p30` | 0 | 17 | 1 | none | GONE | **GONE** | = |

## B11

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p48` | 0 | 24 | 1 | none | GONE | **GONE** | = |
| `p48b` | 0 | 24 | 1 | none | GONE | **GONE** | = |
| `p48c` | 0 | 24 | 1 | none | SAME | SAME | = |
| `p48d` | 0 | 24 | 1 | none | GONE | **GONE** | = |
| `p48e` | 0 | 24 | 1 | none | SAME | SAME | = |
| `p48f` | 0 | 25 | 1 | none | SAME | SAME | = |
| `p48g` | 0 | 25 | 1 | none | SAME | SAME | = |
| `p48j` | 0 | 27 | 1 | none | GONE | **GONE** | = |
| `p48k` | 1 | 0 | 1 | `gap spelling (sema_undeclared_var_use)` use of undeclared identifier '…'; step n | CHANGED | **CHANGED** | = |

## B12

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p48h` | 0 | 20 | 1 | none | GONE | **GONE** | = |
| `p48i` | 0 | 19 | 1 | none | GONE | **GONE** | = |

## B14

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p35` | 0 | 15 | 1 | none | GONE | **GONE** | = |
| `p35b` | 0 | 14 | 1 | none | SAME | SAME | = |

## B1

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p42` | 0 | 20 | 2 | none | SAME | SAME | = |
| `p44` | 0 | 13 | 2 | none | SAME | SAME | = |
| `p51` | 0 | 22 | 1 | none | SAME | SAME | = |
| `p58` | 0 | 23 | 2 | none | SAME | SAME | = |

## B2

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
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

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
|---|---|---|---|---|---|---|---|
| `p49` | 0 | 34 | 1 | none | SAME | SAME | = |
| `p49b` | 0 | 37 | 1 | none | SAME | SAME | = |
| `p54` | 0 | 23 | 1 | none | SAME | SAME | = |
| `p56` | 0 | 16 | 1 | none | SAME | SAME | = |
| `p58b` | 0 | 21 | 2 | none | SAME | SAME | = |
| `p59` | 0 | 12 | 1 | none | SAME | SAME | = |
| `p59b` | 0 | 24 | 1 | none | SAME | SAME | = |

## LIST

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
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

| case | exit | patch lines | judgments | first item | last table, B | now | vs last table |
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
