# The `kiln/spec-row-miss` finding beside the undecided substitutions

## Which readers have one

Counted from the shards, over every reader that did not come out unchanged:

| Rename | Accepted readers with one | Refused readers with one |
|---|---:|---:|
| `03-format` | 0 of 34 | 0 of 42 |
| `04-TargetOptions` | 0 of 545 | 22 of 22 |
| `05-isASCII` | 0 of 733 | 130 of 130 |
| `06-Module` | 0 of 788 | 130 of 130 |
| `07-isDigit-isHexDigit` | 0 of 733 | 130 of 130 |

So no accepted reader shows the tier waiving it. The refused readers do: **the tier by outcome waives it in all of them.** The
"not waived" list of a reader has every key that fails a rule of the tier, and in all of them it names only
`substitution/row-unresolved` (1,381 keys in `04`, 7,786 in each of the others, which are all the findings of that reason). The rule that lets
the miss pass is R3 with `WAIVABLE_OPERANDS` (`waivable_set` in `crates/slip_verify/src/outcome.rs`, WP-350): an operand unit
alone, whose miss the front end places in a discarded substitution. The two `ParamData/flags-default-arg-pending`
findings in three readers of each rename are not in the list either; the rule for paired pending defaults
(`paired_defaults`, same file) lets them pass.

By that reading a rule that takes the undecided substitutions by the fresh-name rule and the other findings by the
tier's own rules takes all of these readers. They are 130 different ones: `06` and `07` have the 130 of `05-isASCII`, and the 22 are among them. No tool with such a rule was run.

## One finding in full

A shard of the runs over all of clang lists the first 64 findings of a reader, and the miss is never among them. So one unit
was judged again by itself, on the tree of patches 00 to 02, with the same rename (`isASCII`), nothing written and
`--findings 200000`. It gives the same count as in the full run (14,905).

| | |
|---|---|
| Reader | `src/clang/lib/StaticAnalyzer/Checkers/DereferenceChecker.cpp` |
| Key | `d1fc591ca12e36c11ea544d50d51857f6a892c170d62120db5eb2e5e9970a432` |
| Kind of finding | `derived_indeterminate` |
| Cause | `unaccounted kiln/spec-row-miss` |
| Kind of key | operands, derived (`#operands:11`), of the entity `f05ba4985378df90` |
| Entity | `template <class, class...> std::__result_of_success<decltype(std::declval<_Fn>()(std::declval<_Args>()...)), std::__invoke_other> std::__result_of_other_impl::_S_test(int)` |
| File | `/usr/include/c++/13/type_traits` |
| Hash before and after | `a36998907d3a3c93af37963cb7283ba46ab82238189e9bb7d8f3f335b73899fc`, equal |

The four reasons in this reader: `substitution/unaccounted` 14,844, `substitution/row-unresolved` 58,
`substitution/unkeyed` 2, `kiln/spec-row-miss` 1.

`_S_test` is what `std::invoke_result` and `std::is_invocable` ask, and its return type fails for whatever cannot be called.
That fits a discarded substitution. Not shown: which use in `CheckerContext.h` or below it starts it, and that the key is
the same one in the other 129 readers.
