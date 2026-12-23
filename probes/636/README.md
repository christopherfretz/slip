# WP-636 probes: a unit that stays, a rejection confined to one file, a connected run, and an existing target class

Fifteen programs that move `legacy` to `acme`. Every source is right as it stands: `unit_stays`
returns 4, `one_file_rejected` returns 7, `connected_run` returns 0 and `existing_target_class`
returns 5, with clang++-19 and g++-14 at C++20 and C++23.
The judged engine (`--judged-control --judge-rounds 40`) publishes one of the fifteen; the other
fourteen runs end `rejected` with no patch.

## `unit_stays`

`dep/dep.h` is read-only and opens `acme::ext`. After the move, `ext::a` inside `acme` finds
`acme::ext`, which has no `a`. The image would be right if `legacy::u()` stayed. The name has
no candidate of its own, and the engine has no step that proposes that a unit stays.
`ext_enum` has nothing beside `u()`; in the other four `k()` shares nothing with it.

## `one_file_rejected`

A macro argument names a declarator at file scope beside an opening
(`#define B(N) namespace legacy { } int N::f() { return 3; }`). C++23:

| Program | Declarations | Ordinary mode moves | Ladders move | Engine moves |
|---|---|---|---|---|
| `same_named` | 2 | 1 | 1 | 1 |
| `same_wide` | 2 | 1 | 0 | 0, `rejected` |
| `header_wide` | 3 | 2 | 0 | 0, `rejected` |
| `two_units` | 4 | 3 | 3 | 0, `rejected` |
| `other_unit_apart` | 4 | 3 | 3 | 0, `rejected` |

In `other_unit_apart` the macro's file shares nothing with the other unit, and that unit
still does not move. The run reports one observer that no judged site accounts for
(`judge_unattributed` 1). The first two columns were measured on WP-594's branch after its
first round, with WP-571 merged. After its second round ordinary mode is the same, and the
ladders move 0 in `same_named` and 2 in `two_units`. The engine build is WP-584's branch with
WP-571 merged, without WP-594. `unit_stays` was run at C++20.

Every image that was published returned the source's value.

## `connected_run`

One rejected unit must not withdraw a connected run. The unit `a.cpp` has the macro of the group
above. Declarations that move, C++23:

| Program | Declarations | Ordinary mode | Ladders before | Ladders after | Engine |
|---|---|---|---|---|---|
| `shared_header` | 6 | 5 | 5 | 1 | 0, `rejected` |
| `second_unit` | 6 | 4 | 5 | 0 | 0, `rejected` |
| `third_unit` | 8 | 6 | 7 | 0 | 0, `rejected` |

"Before" and "after" are WP-594's branch before and after its second round. In the ladders,
what the rejected unit reads stays, a unit that uses what stays is withdrawn too, and so on
to the third unit. The engine rejects the whole run at C++20 and C++23, with one observer that
no judged site accounts for (`judge_unattributed` 1), on the engine build named above.

## `existing_target_class`

`acme` already has a class `Q`, so `legacy::Q` cannot move. Nothing else clashes. `policy` in
`with_policy` says `stay legacy::M`; `without_policy` is the same source with no policy file.

| Program | Expected | Ordinary mode moves | Ladders move | Engine moves |
|---|---|---|---|---|
| `with_policy` | `Q` stays, `M` stays by policy, `N` moves | 0 | stops: internal error, exit 3 | 0, `rejected` |
| `without_policy` | `Q` stays, `M` and `N` move | 0 | 2 (`M`, `N`) | 0, `rejected` |

The engine was run at C++17, C++20 and C++23, on WP-584's branch. The ordinary mode was run at
C++20 on main (`ed4c90c1aa`) and leaves the source as it is (`base_verified`). In the ladders the
pin of `Q` takes back the wrap that keeps `M`, and the check of the final writes stops the run.
