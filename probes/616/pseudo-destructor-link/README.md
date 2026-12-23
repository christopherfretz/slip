# WP-616 probes: the qualifier of a pseudo-destructor in a generic lambda in a template

In `h<int>` the call operator of a generic lambda is still a template, so `p->I::~I()` in it is
still a dependent expression there. The front end keeps that the name was qualified, and has no
link from the expression to the written qualifier. Slip marks the whole of `h<int>` as undecided,
and the changed `return` next to the lambda gets no row of its own.

`pre/m.cpp` is the owned code, `post/m.cpp` the same after `f` moves from `legacy` to `acme`.
After the move the call `f(Q0<T>{}, 0)` picks the other overload. Each program has a twin
`<name>_same` with `return 7;`: the same qualifier beside the same move, and no change.

Exits with g++ 14.2 and clang 19.1, the same at C++17, C++20 and C++23. The Slip columns are an
ordinary `slip migrate run --from legacy --to acme` on `pre/m.cpp`, the same at C++17 and C++23:
`main` is 48cf25e600, `WP-609` that package's head, not landed when this was written.

| program | what it holds | pre → post | rows of the instantiation `h<…>` | main | WP-609 |
|---|---|---|---|---|---|
| `alias_of_parameter` | `using I = T; p->I::~I();` in the lambda | 7 → 50 | undecided as a whole, no changed row | published, wrong | refused |
| `alias_of_int` | `using I = int;` | 7 → 50 | the same | published, wrong | refused |
| `class_type` | `p->X::~X()`, `X` with a user-written destructor | 7 → 50 | the same | published, wrong | refused |
| `ctl_unqualified` | control: `p->~I()` in the lambda | 7 → 50 | a changed row | published, wrong | refused |
| `ctl_no_lambda` | control: `p->I::~I()` in the template itself | 7 → 50 | a changed row; only the pattern is undecided | published, wrong | refused |
| the five `_same` twins | `return 7;` | 7 → 7 | as above, no changed row | published, right | published, right |

By reading, not by a run: WP-609 refuses the first three for the undecided row of the pattern. If
only the pattern's expression gets the link, that row goes and nothing refuses them, since an
undecided instantiation alone is no reason to refuse. So the link, or a way back to the pattern's
expression, is needed on the still dependent expression in the instantiated body too.
