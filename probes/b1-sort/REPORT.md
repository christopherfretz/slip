Not shown by steps 1 to 5 of the ladder; shown on OLD by step 1 with a second `unsigned int[256]` in the unit (`x1`), with the two digests that the package quotes; on NEW it is gone, and it comes back when the map is made without the option.

# WP-1143 — a unit with Boost's sort header that ends without a verdict

| | |
|---|---|
| OLD | `75084005111aeba347e24a9e5e1ae90ad9444147` |
| NEW | `644fb3e3a1a672e56c5d677cf65395d1bef71fb5` (`origin/main` at the start, the merge of WP-1135). Main has since gained `566c32420ddd`: tests, texts and a comment, so it was not measured again |
| CONTROL | NEW with the option withheld from the map (below); a trial build, not pushed |
| Front end | the same pin in all three: `4e74e6cc819491efd8b818cfc5848adcfd3066a4` |
| Boost | Debian's `libboost1.83-dev` 1.83.0-4.2, unpacked in a directory of its own and given with `-I` |
| Run | x86_64, `g++-13` 13.3.0, `-std=gnu++23`; the front end reads libstdc++ 13 (checked with a program: 13, 20250514), level 22 (the default for this compiler name, not checked); `legacy` to `acme`, an empty destination; `--judged-control --judge-rounds 3 --outcome-digest only --placement-assumptions` |

## The cause

`boost/sort/common/util/algorithm.hpp` has `static constexpr const uint32_t tmsb[256]`. Its recorded value is one of the
two derived units of that header. The type written in the value is that of the array with the same element and bound that
the front end evaluated first ([KO2](../../docs/requests/KO2-type-in-the-value-of-a-const-array.md)). On OLD the judge
parses with `odr_uses` and the map does not. If something else in the unit has an `unsigned int[256]` that only `odr_uses`
evaluates, and it comes before `tmsb`, the two parses differ in that one unit.

Boost's sort header alone has no such second array. The program that shows it (`programs/x1`) adds this read-only header
before it:

```cpp
struct Table { unsigned int m[256]; };
template <class T> unsigned int f(T, Table *s) { const unsigned int &n = s->m[1]; return n; }
```

OLD, `x1` (`<boost>` stands for the include directory):

```
no_verdict: pre-image: its digests are not those of the map shard (first: derived <boost>/boost/sort/common/util/algorithm.hpp; 1 differ)
derived <boost>/boost/sort/common/util/algorithm.hpp: 62ad6dc9... (2 units, 0 indeterminate) in the map shard, b533026c... (2 units, 0 indeterminate) in this job
1 reader(s): 0 accepted, 0 not parsed, 0 refused, 1 without a verdict
```

NEW, `x1`: exit 0, a patch is published, the line is absent. CONTROL, `x1`: the OLD lines again, with the same two digests.

The package quotes `62ad6dc9` for the map and `b533026c` for the job. Both agree here. So the original unit had the same two
values in this header. **What made its judge evaluate another `unsigned int[256]` first is not known**: its other header was
not available. To confirm it there, look in that header, and in what it includes, for an array of 256 `unsigned int`
(`uint32_t`).

"2 units" in the line counts the digested units of the header in one reader (`tmsb::<value>` and the operands of
`destroy_object`). It does not count translation units.

## The trials

`derived algorithm.hpp` is the digest of that group in the map's shard and in the judge's, first eight digits.

| Program | Differs from `x1` in | OLD | NEW | CONTROL | derived `algorithm.hpp`, OLD: map / judge |
|---|---|---|---|---|---|
| `x1` | | **no verdict**, 3 of 3 runs | published | **no verdict** | `62ad6dc9` / `b533026c` |
| `x3` | the bound of `Table::m` is 255 | published | published | published | `62ad6dc9` / `62ad6dc9` |
| `x1_notmpl` | no template `f` | published | published | not run | `62ad6dc9` / `62ad6dc9` |
| `x1_after` | the header comes after Boost's | published | published | not run | `62ad6dc9` / `62ad6dc9` |
| `x2` | no Boost: only a `tmsb` of its own | **no verdict** | published | **no verdict** | (its group is `derived a.cpp`) |

- On NEW the map's shard of `x1` has `b533026c`, as the judge's has: the map has changed, not the judge.
- In `x2` the group has one unit, `tmsb::<value>`, so that is the unit that differs. In `x1` the group has two, and that the
  same one differs follows from the trials; the shard of the map does not list its units.
- CONTROL judges such a reader three times. The three files of evidence of `x1` are equal byte for byte, and so are those of
  `x2`. The judge's digest is the same from attempt to attempt, and a second walk of each parse gives the same.

CONTROL is this change of `crates/slip_cli/src/migrate_run/judge.rs`, in the phase `plain map`:

```diff
-            let mut worker = commands::worker_command(run)?;
+            let worker = commands::worker_command(run)?;
-            worker.args.push("--judged-map".into());
```

## The ladder

No run of steps 1 to 5 had the line, on either tree. "Published" is exit 0 and a patch.

| Step | Program | OLD | NEW |
|---|---|---|---|
| 1 | `s1` | published | published |
| 2 | `s2` (`<decimal/decimal>`) | not parsed | not parsed |
| 3 | `s3a` `spinsort`, `s3b` `block_indirect_sort`, `s3c` `pdqsort` | published | published |
| 4, one unit, `-O2 -DNDEBUG` | `s1`, `s3a`, `s3b`, `s3c` | published | published |
| 4, one unit, `-O2 -DNDEBUG` | `s2` | not parsed | not parsed |
| 4, two units, `-O2 -DNDEBUG` | `s1_2u`, `s3a_2u`, `s3b_2u`, `s3c_2u` | published | published |
| 5 | `s5a` spreadsort, `s5b` parallel stable sort, `s5c` sample sort, `s5d` `algorithm.hpp` | published | published |
| beyond it | `x4`: `boost/multiprecision/cpp_dec_float.hpp` before the sort header | published | published |

The digest of the derived group of `algorithm.hpp` on OLD at step 3, map and judge:

| Program | Map | Judge | Units |
|---|---|---|---|
| `s3a` | `0df1ef27` | `0df1ef27` | 18 |
| `s3b` | `4cac1533` | `4cac1533` | 26 |
| `s3c` | `62ad6dc9` | `62ad6dc9` | 2 |

Not run: step 2 as two units (one unit already does not parse), and two units without `-O2 -DNDEBUG`.

## Found beside it

1. The front end does not read libstdc++ 13's `<decimal/decimal>`: `decimal:230:47: unknown machine mode 'SD'`. `g++-13`
   accepts it. So step 2 says nothing about the question. This is a gap of the front end.
2. `slip units --fields --diff` cannot show a row of this kind. On OLD, for the key of `tmsb::<value>` in `x2`, it ends with
   `post-image TU digest differs: stored ..., replay ...`. A likely reason is that its own parse is made without the option;
   this was not traced.

## Limits

- The original unit was not run on NEW. That it is cured there rests on the equal digests and on the control.
- What stays is the limit of [WP-1135](../../spec/landed/migrate/WP-1135.md) §3: an edit that exchanges the two evaluations
  still has the unit refused, and only the front end cures that (KO2).

## Run one again

Each directory of `programs/` is a case in the form of `tests/acceptance/real/README.md`, and that file has the command.
Use `g++-13 -std=gnu++23`, add `-I<boost>`, and for step 4 `-O2 -DNDEBUG`. The line is in `rounds/conflicts.txt` and the two
digests are in the shard of the phase `verify` (`slip dump`), not in what the run prints.
