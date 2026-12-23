# Failed attempts whose holder has no unit

A template attempt that failed before the move and does not happen after it (or
the reverse) leaves a `derived_changed` row. `slip verify` drops the row when
the substitution failed and the unit that holds the attempt is equal in both
images, or accepted. On a slice of LLVM, 22 such groups stayed. This folder has
the smallest program for each cause, with a wrong twin: the same change, but
the attempt had won before, so the program's value changes.

One cause is a defect with a cure (`local-variable`, `lambda`). The others get
no waiver; their programs are here so that a cure of the first does not accept
their wrong twins.

`llvm` moves to `mason`. `before/` and `after/` are the two images (owned
files), `readonly/` is not owned and stays in `llvm`. `after/` is made by hand.

    SLIP=<slip binary>
    ./run.py images  --slip $SLIP      # compile both images, verify the pair
    ./run.py migrate --slip $SLIP      # migrate before/, verify what is published

The two `printer` programs need the headers of LLVM's googletest: set
`GTEST_INCLUDE` to `third-party/unittest/googletest/include` of an LLVM tree.
They are skipped without it.

## The table

Main `ed4c90c1aa6edffcdd04dc367cbdcb86d94f3029`; C++17, C++20 and C++23, which
give the same rows unless said. Values: clang++-19 and g++-14, always equal.
All images build. Main refuses every pair, right and wrong.

| Groups | Program | Values, right | Values, wrong | Rows of the right pair | What tells the wrong twin apart |
| --- | --- | --- | --- | --- | --- |
| 1 | `local-variable/type-stays` | 7, 7 | 50, 7 | `operator\|` `place/no-holder-unit`; `is_bitmask_enum` `outer/unproven` | only `changed ValueInfo::f() const` |
| 17 | `local-variable/operator-stays` | 7, 7 | 50, 7 | the same two | the same |
| 2, 3 | `lambda/literal`, `lambda/pinned` | 7, 7 | 50, 7 | `operator<<` twice, one row per image, `place/no-holder-unit` | `changed t()`, and the row of the operator that won |
| any | `local-variable/side-effect` | none | 50, 7 | | `changed use()`, and the attempt it changes |
| 4 to 14 | `no-waiver/printer` | 7, 7 | 50, 7 | `operator<<` `outer/unproven` | the row's reason, `holder/differs`; `FindFirstPrinter`, `PrintWithFallback` |
| 15 | `no-waiver/stream-operator` | 7, 7 | 50, 7 | `__or_fn` `holder/differs` | only `changed quote(unsigned char)` |
| 16, 22 | `no-waiver/iterator-compare` | 7, 7 | 0, 7 | `__and_fn` `holder/differs`; `__remove_cv_t::<operands>` | only `changed count(...)` |
| 18 to 21 | `failed-both-sides/printer` | 50, 50 | 40, 50 | `StreamSwitch` match, field `attempt`, `place/incomplete` | the row's field and reason: `head`, `attempt/not-attempt` |

"Values" are before and after the move. `right2` and `wrong2` of
`stream-operator` are a second form of the same pair. C++17 gives
`stream-operator` more rows (`__enable_if_t`, `__is_signed_helper`,
`__remove_cv_t`), because the standard library differs there. Rows for
`std::enable_if_t<false, void>` follow from the ones named.

## Groups 1, 2, 3, 17: the holder

The attempt belongs to a local variable's initializer (`unsigned B = ReadOnly |
WriteOnly;`) or to the body of a lambda. Its recorded holder is the variable, or
the lambda's call operator. Neither has a unit, and `units_of` in
`crates/slip_digest/src/attempts.rs` does not go up from there, so the proof
ends with `place/no-holder-unit` although the enclosing function is equal or
accepted. `return ReadOnly | WriteOnly;`, without the local variable, is
accepted; so is the macro of `lambda` used outside a lambda (both tried at C++17).

`slip migrate run` publishes all four right programs at the three standards
(value 7), and a separate verify of the published image refuses it with the
rows of the table. The hand-made `after/` of `lambda/literal` also has a
`changed StringLiteral` row in `t()`; the published one does not, since there
the string's change is declared.

Groups 2 and 3 are one attempt under two keys. The macro turns its argument into
a string, the argument names what moves, and the template argument is
`char[51]` before and `char[52]` after. The two rows have equal digests. A key
that pairs them must not depend on the array bound of a literal. With the holder
found, both rows are accepted one by one, so the pairing is not needed for
this program.

### A trial of the cure

When the holder has no unit, go up: from a closure to the declaration that owns
it, else to the enclosing declaration context, as long as that is a function or
a closure; take the first one that has a unit, and ask today's question about
that unit. Tried in a debug build of main only, without a test suite and without
mutants; only one lambda and one local variable were tried, no nested lambda,
no default member initializer, no constructor.

| Pair | C++17 | C++20, C++23 |
| --- | --- | --- |
| `type-stays`, `operator-stays`, right | verified | no row left except the library's (below) |
| `lambda/literal/right`, `lambda/pinned`, as published | verified | the same |
| all wrong twins, all of `no-waiver` | refused | refused |

A development build that judges with a separate control image publishes none of
the four right programs, at any of the three standards.

### C++20 and C++23: rows of the standard library

With libstdc++ 14, every observer that includes `<compare>` has three
`indeterminate` rows of the library itself (`_S_fp_bits`, `_S_fp_fmt`,
`_S_fp_cmp`; equal digests, cause `spelling/using-enum`, a `using enum` in a
function body). A pair in which no attempt is lost is `not_verified` for them
too. So at C++20 and C++23 the test of a cure is that the `derived_changed` rows
go, not that the verdict is `verified`.

## No waiver: groups 4 to 14, 15, 16, 22

- 4 to 14: a printer of `X` is looked for; nobody prints `X`. The attempt sits
  in an outer attempt that failed in both images. Accepting that removes the
  row, but the outer one keeps an indeterminate row of its own with two different
  digests, so the reader is still not accepted.
- 15, 16: the row's holder is a specialisation (`std::__or_<...>`,
  `std::__and_<...>`) that one image does not have. The row is the same in the
  right and in the wrong pair, and no record says who asked for the
  specialisation.
- 22: a consequence of 16. The unit of `__remove_cv_t` has one row for each
  instantiation, and one instantiation is gone. It is not an attempt.

## Groups 18 to 21: failed in both images

The match of a partial specialisation fails before and after for the same
reason; only the list of declarations that argument-dependent lookup found
differs (two before, one after). Counting "failed in both" as the same outcome
removes the row (also tried in the debug build only): the right pair is accepted
by outcome at C++17, the wrong one stays refused.

## Not known

The digests of groups 1 to 17 are those of the slice; for 18 to 22 only name,
field and reason agree. The slice was C++17.
