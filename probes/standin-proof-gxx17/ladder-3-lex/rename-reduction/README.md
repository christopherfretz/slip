# Class rename refused with equal satisfaction digests

**tool 571ac0082e4d, not yet on main** · Kiln `f207dc27abc4` · GCC and libstdc++ 13.3.0 · GNU C++23

[Six lines, no includes](minimal.cpp) reproduce the CodeGenAction refusal with one unwaived key. [The 46-line case](all79.cpp) reproduces **all 79 original keys** with the same satisfaction names, pre and post hashes, source locations and causes. Its only includes are `<format>`, `<vector>`, `<deque>` and `<optional>`. The LLVM and Clang names in it are local stand-ins. It uses libstdc++ implementation details to exercise those particular declarations.

## Reproduce

With this build of `slip` and `g++-13` on PATH, run each command separately in this directory with a new output directory. [reproduce.sh](reproduce.sh) writes the one-entry database, runs plan, runs the class rename with the original verification flags and returns its exit status. Each baseline exits 1. The controls exit 0.

```sh
bash reproduce.sh minimal.cpp minimal-baseline
bash reproduce.sh all79.cpp all79-baseline
sed 's/int = 0/int/' minimal.cpp > minimal-control.cpp
bash reproduce.sh minimal-control.cpp minimal-nodefault
sed 's/int = 0/int/' all79.cpp > all79-control.cpp
bash reproduce.sh all79-control.cpp all79-nodefault
```

Each candidate patch changes just two tokens, the class name and its use. The input stays unchanged. GCC 13 compiled both the original and the applied candidate to objects for each of the four runs. These are compile-only translation units. No linking is required.

## Verdict

The proposal is accepted at reduction. Both baseline runs then print these lines at judgment.

```text
verify: verified 0, unchanged 0, mismatch 1, not_parsed 0, unverifiable 0, never_parsed 0, failed 0
tier not_accepted: strict 0, by_outcome 0, not_accepted 1; run reasons no_observer
spellings: passed 1, failed 0
state not_verified
renamed 2 places; 0 written unjudged; 0 left
```

The six-line case has exactly two findings.

```text
finding indeterminate f<int>(int): 1 observer(s), first case.cpp: case.cpp:4:17
finding derived_indeterminate bindings in the satisfaction of HasElement<legacy::Widget>: 1 observer(s), first case.cpp: case.cpp:5:27
```

Only the second is unwaived. In both fixtures the sole `not_waived` group is rule `r3`, kind `satisfaction`, cause `unaccounted substitution/row-unresolved`. All findings have equal pre and post digests. N1, N2, N3 and records hold in all four runs.

| Fixture | Findings | Unwaived keys | fresh_name.keys | Final state |
| --- | ---: | ---: | ---: | --- |
| minimal | 2 | 1 | 0 | not_verified |
| minimal without default | 1 | 1 | 1 | verified_by_outcome |
| all79 | 2,167 | 79 | 0 | not_verified |
| all79 without default | 2,166 | 79 | 2,166 | verified_by_outcome |

Removing only `= 0` drops one finding, `unaccounted ParamData/flags-default-arg-pending`, at the explicit specialization. **Every remaining key and digest is unchanged.** Testing the pending default alone also gave `verified_by_outcome`. In `crates/slip_cli/src/verify_job.rs:2715`, `substitutions_alone` counts the whole reader only when every finding qualifies. One unrelated pending argument sets that count to zero, even when that argument would pass separately. The result is consistent with WP-948 §§3–4. The final outcome and CLI exit distinguish the cases even though the unresolved group is present in both reports.

The [original reader](../turn-7/rename-refusal.md) had 36,342 findings. Its non-substitution findings include two pending-default records for `createFunctionToLoopPassAdaptor` and one `kiln/spec-row-miss` for `ResultHasInvalidateMethod::check`. The reduction needs only one pending default. It isolates a sufficient condition without assigning the whole original refusal to one of those three records.

For a variant with **one finding total**, `bash reproduce.sh single.cpp single-baseline` also exits 1. It has only the equal unresolved satisfaction. It takes a different path because the unrelated dependent member `t.Widget` fails N2. The two main fixtures preserve the original four passing checks.

## Original keys by constraint

Both auxiliary renames yield the same 79 keys. [keys.tsv](keys.tsv) gives each original key once, its common digest and the full satisfaction name. Counting declarations gives **14 constraints under 12 qualified names**. The three constrained partial specializations of `__iter_concept_impl` each contribute three. The first ten rows account for 74 keys.

| Constraint | libstdc++ 13 | Keys |
| --- | --- | ---: |
| `std::ranges::__cust_imove::__adl_imove` | bits/iterator_concepts.h:109 | 14 |
| `std::__format::__formattable_float` | format:1318 | 14 |
| `std::__detail::__has_member_element_type` | bits/iterator_concepts.h:260 | 11 |
| `std::ranges::__cust_swap::__adl_swap` | concepts:186 | 11 |
| `std::__detail::__weakly_eq_cmp_with` | concepts:294 | 8 |
| `std::__detail::__partially_ordered_with` | concepts:317 | 4 |
| `std::__detail::__iter_concept_impl` with iterator concept | bits/iterator_concepts.h:518 | 3 |
| `std::__detail::__iter_concept_impl` with category only | bits/iterator_concepts.h:525 | 3 |
| `std::__detail::__iter_concept_impl` primary traits fallback | bits/iterator_concepts.h:533 | 3 |
| `std::three_way_comparable` | compare:461 | 3 |
| `std::__ptr_traits_elem` with element type | bits/ptr_traits.h:87 | 2 |
| `std::__detail::__cpp17_iterator` | bits/iterator_concepts.h:323 | 1 |
| `std::__detail::__iter_with_nested_types` | bits/iterator_concepts.h:382 | 1 |
| `std::__detail::__3way_builtin_ptr_cmp` | compare:529 | 1 |

Three examples from the stored cause records are `013853a2f243112e` (element type of a vector iterator over MachineBasicBlock pointers), `08203689db012403` (ADL iter_move on its const iterator) and `000c20fe48502dbd` (floating-point formatting of `__int128`). The six-line case models the first requirement. All 79 original locations also record `unaccounted substitution/unaccounted` behind the assigned unresolved-row cause.

## After the join

**CodeGenAction.cpp now passes by outcome.** Slip main `796d7b4c56a2` with Kiln `f207dc27abc4` used a clean release build and a new store per case. The three fixtures ran through [reproduce.sh](reproduce.sh) without changing their sources.

| Reader | Final state | Exit | Findings | `fresh_name` keys |
| --- | --- | ---: | ---: | ---: |
| `minimal.cpp` (six lines) | `verified_by_outcome` | 0 | 2 | 1 |
| `all79.cpp` | `verified_by_outcome` | 0 | 2,167 | 2,166 |
| `single.cpp` | `not_verified` | 1 | 1 | 1 |
| `clang/lib/CodeGen/CodeGenAction.cpp` | `verified_by_outcome` | 0 | 36,342 | 36,339 |

The negative control still fails N2 at `single.cpp:5:44` because `t.Widget` is a dependent name. Its one eligible key remains undecided. The other three readers pass N1, N2, N3 and records.

The real check isolated **one of the original 45 readers** using its unchanged compilation database entry and all 1,148 owned paths. It repeated `clang::TargetOptions` → `TargetOptions_clang` with `--kind class --free-in llvm --candidate-patch`. The observer ID, content IDs and sizes of all 938 verification inputs, ordered findings and cause records match the [earlier refusal](../turn-7/rename-refusal.md). The same 79 unresolved satisfaction keys remain. All 36,342 findings have equal pre and post digests. The records now decide 36,339 substitution keys while the outcome rule handles the two pending-default findings and one specialization-row miss.

```text
tier by_outcome: strict 0, by_outcome 1, not_accepted 0
decided by records: 1, of which fresh_name: 1 readers, 36339 keys
spellings: passed 18, failed 0
state verified_by_outcome
```

The rename took **78.38 s** wall time excluding planning. Peak simultaneous RSS was **3,229 MiB** across Slip and its worker, sampled every 0.1 s. GNU time reported 3,213 MiB maximum RSS for one process. The candidate changed 22 places in nine files and left 183 sites outside the one-reader plan. No candidate was applied.
