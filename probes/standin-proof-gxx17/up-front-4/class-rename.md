# Renaming the class that collides

UP-FRONT PASS TOOL (`work/wp-944-rename-class` `73933e5774f5`, UNLANDED, APPROVED AS A HEAD ONLY), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++17` and `-std=gnu++23`, aarch64, level 22, closed world, `-DNDEBUG`, class rename by `slip rename`.

**GNU++17 produced a patch. GNU++23 refused the same edits.** Both
runs reached the same 41 readers. The other 63 read no changed file.
The strict check marked all 41 as mismatches in both runs. The outcome
check released all 41 at GNU++17 and none at GNU++23.

| Standard | Final state | Exit | Sites | Files | Readers reached | Wall s | CPU s | Peak GiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| GNU++17 | `verified_by_outcome` | 0 | 137 | 38 | 41 | 185.65 | 733.55 | 5.82 |
| GNU++23 | `not_verified` | 1 | 137 | 38 | 41 | 250.48 | 989.52 | 6.51 |

## What prevented the GNU++23 patch

There was one refusal reason, `r3 satisfaction` with cause
`unaccounted substitution/row-unresolved`. The 41 readers had **957
occurrences of 61 distinct keys**. Of those readers, 33 had 15 each,
one had 55, five had 57 and two had 61. All 41 included a check of
`std::__detail::__3way_builtin_ptr_cmp` at `compare:529:15`.

| libstdc++ 13 header | Distinct keys | Line and column (occurrences) |
| --- | ---: | --- |
| `bits/iterator_concepts.h` | 27 | 109:10 (200), 260:15 (132), 323:15 (7), 382:15 (7), 518:14 (82), 525:14 (82), 533:14 (82) |
| `concepts` | 17 | 186:10 (132), 294:15 (64) |
| `format` | 14 | 1318:13 (112) |
| `bits/ptr_traits.h` | 2 | 87:12 (16) |
| `compare` | 1 | 529:15 (41) |

Every reported finding was `derived_indeterminate`. The source and
image digests matched in every group, including the 61 above. The
reports listed all 63,846 occurrences in 16,050 groups at GNU++17
and all 142,741 in 28,643 groups at GNU++23. No key remained unwaived
at GNU++17. The GNU++23 run wrote no patch.

## Sites and residue

The two edit sets contain the same 137 replacements at the same offsets
in 38 files. The 38 image file contents also match across the two runs.
There is one literal edit and 136 spelling obligations. All 136 passed.
112 sites are shared by multiple readers. There were no unresolved edits,
stale rules or unused rules.

Both runs report two `mention` sites in
`clang/include/clang/Basic/TargetOptions.h`. The file banner at 1:10
names `TargetOptions.h` and the documentation at 10:24 names
`clang::TargetOptions`. Both are comments. There were zero `dependent`,
`not_compiled` and `not_planned` residue sites.

## GNU++17 build and tests

I applied the 52,342-byte patch with zero fuzz to a disposable copy.
All 38 changed files matched the stored image byte for byte. I rebuilt
104 of 104 translation units with g++ 13, dropping the driver-only
`--gcc-install-dir` argument. I rebuilt the clangSupport, clangBasic
and clangLex archives and linked BasicTests. **81 passed, 3 skipped,
0 failed.** The test list and every individual result matched the
stand-in baseline. I discarded the copy and verified that all 318
owned files in both input trees still matched their original hashes.

## Method

I used Slip `73933e5774f522c463c5e570cbb7ca8dadf79f0b` and its pinned Kiln
`10fb7ab215fa`. The request was `slip rename --from clang::TargetOptions
--to TargetOptionsClang --kind class --dependent offer` with `--patch`
and `--report`. The original tree stayed untouched. I ran GNU++17 first,
then GNU++23, with a separate closed-world plan and store for each.
Only the standard flag changed in the 104 commands. The GNU++17 arguments
also match the earlier GNU++17 database after normalizing the copy’s path
and splitting its command strings.

Both checks used four workers, a 9 GiB budget, the same 318 owned
paths, the remaining paths read-only, and no override for residue,
parse errors or partial results. Wall and CPU time cover the rename
command. Peaks are minute samples of shared pool memory less inactive
file cache, out of 16 GiB. The build check is separate.

Both plans had `closed_world: true`. Native rename reported
`closed_world_effective: false` in both cases. Neither run used
`--write`.
