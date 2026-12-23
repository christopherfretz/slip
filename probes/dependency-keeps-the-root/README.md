# A dependency that keeps the old root

Hand programs for WP-703: owned code moves from `legacy` to `acme`, a read-only dependency (`dep/`) keeps `legacy`.
Evidence only, no product change. Measured at main 22aec6aaec, x86_64, libstdc++ 14.

`SLIP=<slip binary> OUT=<scratch dir> python3 run.py [program ...]` prints, at C++17 and C++23: the program's value with
g++ 13 / g++ 14 / clang 19; the same for the plain image (`acme` for every `legacy` of `own/`) and, where `hand/`
exists, for an image written by hand, each with `slip verify`'s answer; then what the engine
(`--judged-control --judge-rounds 40`) and the ladders (`--site-ladders --judge-rounds 10`) publish.
"Published" means a patch that is not empty.

## A candidate that was never viable is lost

After the move, argument-dependent lookup no longer reaches the dependency's `operator<<` template. The image is right in
all of these.

| program | value | right image | published | what decides |
|---|---|---|---|---|
| `direct-not-viable` | 3 | plain | yes | |
| `trait-not-viable`, `trait-not-viable-ostream` | 40, 42 | plain | yes | the printer trait's attempt has account 0: the vanished attempt alone is accepted |
| `trait-not-viable-account` | 40 | plain | no | a helper with a deduced return type (`decltype(auto)`) puts 1 on the outer attempt's account |
| `trait-not-viable-default` | 40 | plain | no | a constructor template's default argument reads a static member initialized from another template's member: again 1 |
| `trait-not-viable-duration` | 40 | plain | no | the same through `std::chrono::duration` |
| `trait-not-viable-account-skipped`, `skipped-include` | 40, 5 | plain, `hand/` | no | an `#include` skipped by an `#if`: the unit's owned lists are incomplete, which rejects by itself |

In the three account programs `slip verify` refuses exactly two entries: `r4 unaccounted substitution/unaccounted
deduction` (the outer attempt) and `r1 derived_changed` with `outer/unproven` (the lost attempt under it, and its alias).
`front-end/` holds the two causes of the account in six lines or less, each with a control whose account is 0.

## A lost candidate that was chosen

| program | value | plain image | right image (`hand/`) | verify on it | published |
|---|---|---|---|---|---|
| `direct-chosen-function` | 5 | does not compile | 5, `legacy::weigh(...)` | accepted | nothing |
| `direct-chosen-other-takes-over` | 5 | **6** | 5, `legacy::` | accepted | nothing |
| `direct-chosen-operator` | 3 | does not compile | 3, `legacy::operator<<(s, ...)` | refused: `changed`, `main()` | nothing |
| `trait-chosen` | 3 | **40** | 3, `using legacy::operator<<;` in `acme` | refused: `added`, two keys | nothing |

No wrong image is accepted. The called name has no site in the plan, so its qualified form is never proposed.

## Wrong twins: the lost candidate's trial left something behind

| program | before | after | main 22aec6aaec |
|---|---|---|---|
| `attempt-leaves-a-value` | 50 | 7 | **publishes the wrong image**, engine and ladders; verify accepts it by outcome |
| `trial-leaves-a-value` | 50 | 7 | **publishes the wrong image**, engine and ladders; verify finds nothing |
| `attempt-defines-a-friend` | 50 | 7 | nothing published: `changed`, `main()` |

In the first two, trying the candidate instantiated a static data member of a class template, whose dynamic
initialization then runs at another place in the start-up order, or not at all. The standard leaves that order
unspecified, but all three compilers give 50 before and 7 after. In `trial-leaves-a-value` the candidate is an ordinary
function, so there is not even a substitution key. A comparison of the start-up order refuses both (WP-631).

## Two refusals of the plan that lose nothing

| program | value | published | what it shows |
|---|---|---|---|
| `directive-many-later` | 5 | yes | `using namespace GPU;` is refused `directive_visibility_unknown: u1_basis`; the directive stays as written and the image is right |
| `directive-eight-later` | 5 | yes | the same with two declarations fewer: not refused |
| `directive-split-elsewhere` | 5 | yes | the same with one declaration after the directive: not refused |
| `array-bound-split-inner` | 3 | yes | the definition `Ref sys::host()` is refused `declarator_placement_unknown`, offered two spellings, `confirmed`, and published as `acme::sys::host` |
| `refused-offered-rejected` | 43 | no | the same refused site beside the cause of `trait-not-viable-account`: the judged image holds `acme::sys::host`, the site reads `confirmed`, but `rung 0`, and the unit is rejected for the other cause only |

The directive is refused when the dependency opens a namespace below the nominated one anywhere in the program AND more
than eight members are declared after the directive in the unit: the sample of later members is then cut, and
`decide` in `crates/slip_reduce/src/directives.rs` takes a cut sample for a possible later stayer.

A site that is refused with candidates, `confirmed`, and `rung 0` in the summary of a rejected run was therefore written
and answered right: a rejected run sets every site back to the original text (`reset_all` in
`crates/slip_reduce/src/ladder.rs`), and rung 0 names that text, not the first candidate. These programs reach the state
with `declarator_placement_unknown`; none of them reaches it with `spell_rejected`.

## Control: a standard header at C++20 and C++23

`chrono-only` moves one struct in a unit that includes `<chrono>` (value 3, plain image right): published at C++17,
nothing published at C++20 and C++23. At C++20 and C++23 a unit that includes these headers is refused for constraint
checks without a complete record; separate work. `trait-not-viable-duration` has those entries at C++23 beside its own.
