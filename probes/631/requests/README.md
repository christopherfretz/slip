# WP-631 probes: requests of an instantiation, and the order at start-up

Pairs that attack one idea: compare, per unit, a log of every request of an implicit
instantiation (a variable's definition, a function's body, a class made complete), in the
order of the text, whether or not it was made before. Aim: an equal log and a changed exit.

Layout as in `../moments`: `pre/` and `post/` (the owned code, in `legacy` and in `acme`) and
`dep/` (read-only, the same on both sides). Build one with
`g++-14 -std=c++17 -w -Idep pre/*.cpp && ./a.out; echo $?`, then `post`. Values: g++ 14.2,
clang 19.1, no `-O` flag, at C++17, C++20 and C++23 in this order. `main`: an ordinary
`slip migrate run --from legacy --to acme` at ed4c90c1aa on `pre/`, and the exit of the
image it publishes with each compiler, at the same standards.

## A class asked for in a dropped candidate

`cf<int>` (constexpr, needs `C<int>` complete, and through it the body of `af<int>` and
`X<int>::m`) is named in `y`. After the move `hit(E)` meets one more candidate in `acme`.
Dropping it asks for `C<int>` too, in the initializer of `x`, before `a`. g++ makes the body of
`cf<int>` at the end of the unit, so the new request is its first one, and `X<int>::m` starts
before `a` (45) and not last (27). clang makes `cf<int>` at once, so for it the request is a
repeat. By reading: the only new request is that of a class that clang had already completed (and
of what the check itself forms); no request of a variable or a body is added at depth 0.

| program | what differs | g++ 17 20 23, before → after | clang 17 20 23, before → after | main |
|---|---|---|---|---|
| `class_moved` | the ordinary function `hit(C<int>)`: the class is a parameter by value | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_ctl` | control: no overload in `acme` | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_ref` | `hit(const C<int>&)`: a reference parameter | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_ref_ctl` | control: no overload in `acme` | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_base` | `hit(D<int>)`, and `C<int>` is the base of `D<int>`; `cf<int>` asks for `D<int>` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_base_ctl` | control: no overload in `acme` | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_ret` | a function template whose return type has `sizeof(C<int>)` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_ret_ctl` | control: no overload in `acme` | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_call_ret` | a function template with `sizeof(mk<int>())`; `C<int>` is the return type of `mk<int>` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_call_ret_ctl` | control: no overload in `acme` | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_da_tmpl` | a function template with `sizeof(C<int>)` in a default template argument | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_da_tmpl_ctl` | control: no overload in `acme` | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_da_fn` | a function template that calls `sz` in its return type; a default argument of `sz` has `sizeof(C<int>)` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | not run yet |
| `class_moved_da_fn_ctl` | control: no overload in `acme` | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | not run yet |
