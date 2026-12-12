# Group 8: a candidate only the post image considers, removed by SFINAE (a verify grading gap)

This one is not a Kiln request and not a Slip plan defect. It records two
`slip verify` rejections from the lib-support-slice measurement of the C-1
counterfactual (branch `probes/cf-c1-judged`,
`evidence/cfc1/llvm-mason-343471-*/verify-report.json.gz`), together with
two minimal shapes that verify.

## The hub evidence

Rule `--from llvm --to mason`, closed world. Observer `lib/Support/SpecialCaseList.cpp`.
The report's only two findings there that are not `derived_indeterminate`:

    derived_changed  "bindings in deduction of template <class, class> type-parameter-0-0
                      llvm::BitmaskEnumDetail::operator|(type-parameter-0-0, type-parameter-0-0)
                      <mason::sys::fs::perms>"
                     file include/llvm/ADT/BitmaskEnum.h, post at line 151 col 13 (substitution)
                     pre: null   post: 3ff9e93d632baf77538534d14dc4c54c3412c428c69c422560e3ec5a53c130f0

    derived_changed  "bindings in the match of llvm::is_bitmask_enum<type-parameter-0-0,
                      typename enable_if<sizeof (E::LLVM_BITMASK_LARGEST_ENUMERATOR) >= 0, void>::type>
                      for <mason::sys::fs::perms, void>"
                     file include/llvm/ADT/BitmaskEnum.h, post at line 102 col 8 (substitution)
                     pre: null   post: 704df0be7a67d41541f138ac87a6dad34ba1ac76235ad8ef8a09809dfb247b88

The other 157 findings for that observer are `derived_indeterminate`. No
finding says that any call's resolution or selected function changed.

## Reading

`perms` (a plain enum with its own `operator|` in `sys::fs`) moves. A use of
`perms | perms` from code that stays then reaches, by ordinary lookup, the
`using BitmaskEnumDetail::operator|;` in `llvm`, a candidate the pre image
never considered there. Its deduction fails by SFINAE: the `is_bitmask_enum`
partial specialization does not match `perms`, which has no
`LLVM_BITMASK_LARGEST_ENUMERATOR`. The callee is still `perms`' own operator,
found by argument-dependent lookup. The two records are the discarded
candidate's substitution, present on one side only.

This is the mirror image of the class of WP-159: a candidate only one side
considers, removed by SFINAE. Under the outcome tier, failed substitutions
are evidence, not a gate. It belongs to verify's discarded-candidate reader
(WP-159, parked), not to the projection (WP-405).

## Minimal shapes (both verify)

`verify.sh <shape>`: closed-world `slip migrate run`, then the corpus
harness's judge (`slip parse` of the migration plan into a fresh store,
`slip verify --root --post`). Each directory has its `verify-output.txt`:
the verdict and the plan's patch.

- `a-specialized-trait`: `is_bitmask_enum` specialized for
  `sys::fs::perms`, which moves; the specialization stays and its argument
  is respelled `::acme::sys::fs::perms`. `verdict: verified`.
- `b-own-operator`: LLVM's shape. `src/dep/bm.h` (read-only) holds
  `is_bitmask_enum` with the `LLVM_BITMASK_LARGEST_ENUMERATOR` partial
  specialization, `BitmaskEnumDetail::operator|` and the `using`. `perms`
  and its own `operator|` move. A staying `legacy::sys::fs::mode()` writes
  `r | w`, respelled `::acme::sys::fs::r | ::acme::sys::fs::w`.
  `verdict: verified`.

Neither reproduces the two records. The corpus call site that produces them
is not identified; the findings carry no call-site location.
