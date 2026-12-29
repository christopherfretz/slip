# Printed text and namespace moves

Of 15 cases across eight programs, records refused 10. For those 10, Kiln reported
**4 equal, 4 equal in core, 2 different, 0 unknown**. Two core matches changed
`name_text`, two changed `spelled_text`, and none changed both. Slip stored
the two differences as unknown. The compiled comparison returned 4 equal,
6 strings only and 0 differs.

The two p24 cases account for the discrepancy. In both, the length of the string
changes a template argument. The compiler comparison pairs the two specializations
by order. A strings-only result here does not establish that the same function
was called.

## First judgment of each move

17 means `-std=c++17` and 23 means `-std=gnu++23`. Exit and publication are
from the digest-off run. All list items have class `proof`. The letters below
identify the exact kinds and entities in the following sections. A dash means
none. The records column gives the decision after processing the verify shard
and identifies every refusing row. The digest columns give Kiln's raw comparison.

| Case | Exit / published | List | Records / refusing rows | Unit | init_order | Live / non-equal rows | Compiled / first symbol |
|---|---|---|---|---|---|---|---|
| p18 17 | 1 / no | C | verified, accepted / — | Equal | Equal | 2 / — | image fails to compile / — |
| p18 23 | 0 / yes | — | verified, accepted / — | Equal | Equal | 2 / — | equal |
| p22 17 | 1 / no | U | mismatch, refused / U | Equal | Equal | 7 / — | equal |
| p22 23 | 1 / no | U | mismatch, refused / U | Equal | Equal | 7 / — | equal |
| p23 17 | 1 / no | S | mismatch, refused / S | Equal | Equal | 6 / — | equal |
| p23 23 | 1 / no | S | mismatch, refused / S | Equal | Equal | 6 / — | equal |
| p24 17 | 1 / no | R, D30 | mismatch, refused / R, D30, D40 | Different | Equal | 228 / M | strings only / `_ZN6legacy4proj3runEv` |
| p24 23 | 1 / no | R | mismatch, refused / R | Different | Equal | 234 / M | strings only / `_ZN6legacy4proj3runEv` |
| p25 17 | 1 / no | H | mismatch, refused / H | EqualInCore | Equal | 7 / H | strings only / `_ZN6legacy4proj6Parser6handleEi` |
| p25 23 | 1 / no | H | mismatch, refused / H | EqualInCore | Equal | 7 / H | strings only / `_ZN6legacy4proj6Parser6handleEi` |
| p26 17 | 0 / yes | — | mismatch, accepted / — | Equal | Equal | 7 / — | equal |
| p26 23 | 0 / yes | — | mismatch, accepted / — | Equal | Equal | 7 / — | equal |
| p27 23 | 1 / no | F | verified, accepted / — | EqualInCore | Equal | 11 / F | strings only / `_ZN6legacy4proj7FixtureC2Ev` |
| p28 17 | 1 / no | R | mismatch, refused / R | EqualInCore | Equal | 6 / R | strings only / `_ZN6legacy4proj3runEv` |
| p28 23 | 1 / no | R | mismatch, refused / R | EqualInCore | Equal | 6 / R | strings only / `_ZN6legacy4proj3runEv` |

## List items and refusing records

Each entry below is one item or row unless multiple kinds are listed.

- **C** — `compiled`, no entity. The image cannot find `conv` in C++17.
- **U** — `Removed` `legacy::proj::<using_directive legacy::proj::instr::shared>`
  and `Added` `acme::proj::<using_directive acme::proj::instr::shared (the part the rule moves)>`.
- **S** — `Changed` `legacy::proj::Ctx`, `Added` `acme::proj::Ctx::<static_assert>`
  and `Removed` `legacy::proj::Ctx::<static_assert>`.
- **R** — `Changed` `legacy::proj::run()`.
- **D30** and **D40** — two `DerivedChanged` rows each, with N equal to 30
  and 40 respectively. The list groups each pair under the N=30 name.
  - `bindings in default argument 3 of std::__rvalue_stream_insertion_t for <std::__cxx11::basic_stringstream<char> &, char[N]>`
  - `bindings in deduction of template <class, class> type-parameter-0-0 && std::operator<<(type-parameter-0-0 &&, const type-parameter-0-1 &)<std::__cxx11::basic_stringstream<char> &, char[N]>`
- **H** — `Changed` `legacy::proj::Parser::handle(int)`.
- **F** — `compiled`, first user `legacy::proj::Fixture::Fixture()`, nearby entity
  `legacy::proj::Fixture`. The changed function name has no accepted text pair.

For p26 the shard reports `Changed` on `legacy::proj::(anonymous namespace)::blk`.
The records decision accepts the reader in both modes. Neither has a refusing row.
For p24 the remaining derived indeterminate findings do not appear among the
refusing rows.

## Every live row other than Equal

All are functions. Kiln supplies component flags only for EqualInCore.

| Key | Function | Verdict | position | name_text | spelled_text |
|---|---|---|---|---|---|
| M | `Msg::operator<<<char[30]>(const char (&)[30])` | Removed | — | — | — |
| M | `Msg::operator<<<char[40]>(const char (&)[40])` | Added | — | — | — |
| M | `legacy::proj::run()` | Different | — | — | — |
| H | `legacy::proj::Parser::handle(int)` | EqualInCore | false | true | false |
| F | `legacy::proj::Fixture::Fixture()` | EqualInCore | false | true | false |
| R | `legacy::proj::run()` | EqualInCore | false | false | true |

On p24, both sides report `NotCovered(the order model is not sure of this unit: use outside a function)`
for order effects. Slip's `requalify/outcome.rs` maps Different with an unknown
order state to Unknown and discards the rows. The stored reason is
`order.sequence: different; order.effects: source: NotCovered(the order model is not sure of this unit: use outside a function)`.
The compiler comparison pairs `_ZN3MsglsIA30_cEERS_RKT_` with
`_ZN3MsglsIA40_cEERS_RKT_` with `by_order=true`. The text changes from
`expected throw: vend::Missing` to `expected throw: ::legacy::vend::Missing`.

## p18 in GNU C++23

The published patch leaves `conv<::legacy::Nano, ::legacy::Micro>(ns)` unqualified
at the call. The published file compiles as supplied. Appending
`template struct acme::proj::Waiter<long>;` makes g++ reject the call in
`Waiter<long>::f()` because `conv` is undeclared. The source with
`template struct legacy::proj::Waiter<long>;` compiles. The original one-command
database never instantiates this specialization.

## Method

- Programs from `probes/shapes-1229` at `42f143864f4b62fe5ff410f302d227b44302d815`.
  Slip `df3fdab9ce25410becbc3d2bd7a762c45a1fff83`, Kiln
  `fc50b3ff164acfdef23cca74e760acf6ab314db7`, g++ 13.3.0 on AArch64.
- One command per case, `-I ro -c src/a.cpp` with the standard above. Move
  `legacy` to `acme` using `--closed-world --placement-assumptions --judged-control --max-rounds 12 --owned src --unobserved src --unlisted-readonly`.
  This build takes the empty decisions file as `--policy`. No stays.
- A second run with `--outcome-digest first --cross-check-compiled` recorded a
  digest even for refused readers. All 15 overlays had identical file entries
  to their digest-off controls. A separate probe replayed each original plan
  and overlay with `with_judged_move` on the source and identity on the image,
  printing Kiln's `compare` result before Slip converts it to a shard.
- The judge skipped compilation for all 10 records refusals. A separate probe
  compiled both trees to assembly with the same g++, mapped image paths back
  to source paths and invoked the pinned `compare_symbols` with the source and
  image symbol rows from the control shards. Strings only denotes its
  `Strings` verdict before any text waiver. The five other cases provided
  controls. Neither probe changed a judgment or a published file.
