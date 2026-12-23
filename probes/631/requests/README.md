# WP-631 probes: requests of an instantiation, and the order at start-up

Pairs that attack one idea: compare, per unit, a log of every request of an implicit
instantiation, in the order of the text, whether or not it was made before, each with the
instantiation that raised it. Aim: an equal log and a changed exit.

- Tier 1 log: the requests of a variable's definition, a function's body, a complete class, and the
  explicit instantiation directives.
- Tier 2: also the smaller steps that are done once: the declaration of a specialization, a default
  argument, a default member initializer, an exception specification, the satisfaction of a
  concept, the definition of a member enumeration.

No such log exists. What it would hold is by reading the program.

Layout as in `../moments`: `pre/` and `post/` (the owned code, in `legacy` and in `acme`) and
`dep/` (read-only, the same on both sides). Build one with
`g++-14 -std=c++17 -w -Idep pre/*.cpp && ./a.out; echo $?`, then `post`. The values are the exits at
C++17, C++20 and C++23, with no `-O` flag; `-` is a standard the program is not written for. g++ is
14.2, clang 19.1, and the front end is Kiln at ec5500e90 used as a compiler. `main` is an ordinary
`slip migrate run --from legacy --to acme` at ed4c90c1aa on `pre/`: whether it publishes the move, and the
exits of the published image with g++ and clang. `ladders` is the same with
`--site-ladders --judge-rounds 10`.

## A class asked for in a dropped candidate

`cf<int>` (constexpr, needs `C<int>` complete, and through it the body of `af<int>` and
`X<int>::m`) is named in `y`. After the move `hit(E)` meets one more candidate in `acme`.
Dropping it asks for `C<int>` too, in the initializer of `x`, before `a`. g++ makes the body of
`cf<int>` at the end of the unit, so the new request is its first one, and `X<int>::m` starts
before `a` (45) and not last (27). clang and the front end make `cf<int>` at once, so for them the
request is a repeat: the log has the difference only if repeats are rows.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end before → after | main (g++/clang) |
|---|---|---|---|---|---|---|
| `class_moved` | the ordinary function `hit(C<int>)`: the class is a parameter by value | differs: `C<int>` is asked for at `x` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same |
| `class_moved_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `class_moved_ref` | `hit(const C<int>&)`: a reference parameter | differs: `C<int>` is asked for at `x` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same |
| `class_moved_ref_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `class_moved_base` | `hit(D<int>)`, and `C<int>` is the base of `D<int>`; `cf<int>` asks for `D<int>` | differs: `D<int>` is asked for at `x`; the row of `C<int>` belongs to `D<int>` and is equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same |
| `class_moved_base_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `class_moved_ret` | a function template whose return type has `sizeof(C<int>)` | differs: `C<int>`, raised by the signature of `hit<E>` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same |
| `class_moved_ret_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `class_moved_call_ret` | a function template with `sizeof(mk<int>())`; `C<int>` is the return type of `mk<int>` | differs: the same | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same |
| `class_moved_call_ret_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `class_moved_da_tmpl` | a function template with `sizeof(C<int>)` in a default template argument | differs: see below | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same |
| `class_moved_da_tmpl_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `class_moved_da_fn` | a function template that calls `sz` in its return type; a default argument of `sz` has `sizeof(C<int>)` | differs: see below | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same |
| `class_moved_da_fn_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |

Who raises the row of `C<int>`, by reading:

- `class_moved`, `_ref`: the check of `hit` at `x`, so depth 0.
- `class_moved_da_tmpl`: the default template argument is substituted while the arguments of `hit<E>` are
  deduced. It is no step of its own that is kept, so the requirer is the candidate `hit<E>` (or depth 0,
  if a log does not name candidates). `hit<E>` is in one image only: a difference both ways.
- `class_moved_da_fn`: the default argument of `sz<E>` is a step of its own, done once, and it is the
  requirer. At depth 0 (or in the signature of `hit<E>`) there is only a request of that default argument,
  which is tier 2. A tier 1 log still differs here, because the default argument is used in one image
  only and its list is therefore in one image only. Once the same default argument is used later in both
  images, the lists are equal: `defarg_*` below.

## A smaller step asked for in a dropped candidate

The body of `af<int>` needs `X<int>::m`. Something smaller than a body, a class or a variable asks for
that body, once: the step. Both images take the step later, in `z`, after `a` and after `X<long>::m`
is first needed. After the move, a dropped candidate at `x` takes it first. Exit 30 to 39 with g++ is
the order a, long, int to int, a, long; 57 to 54 with clang is long, int, a to int, long, a.

In `*_late` the later use is in the body of `cf<int>`, named in `y`, before `x`. clang and the
front end take the step there in both images, g++ at `x` in the image only, as in `class_moved`.

By reading, at tier 1 these logs are equal: the candidate asks at depth 0 only for the step,
which is no row, and the row of the body of `af<int>` belongs to the step, in both images. If a log
without the steps gives that row to depth 0 instead, it differs in the programs without
`_late`, but not in `*_late`: a step is done once, so a front end that did it for `cf<int>` does not
ask for the body again at `x`, and the log is equal in either reading.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end before → after | main (g++/clang) |
|---|---|---|---|---|---|---|
| `sig_rank` | declaration of a function: the candidate `hit<int>` itself has the return type `decltype(af<int>())`; it deduces and loses on rank | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `sig_rank_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `sig_rank_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `sig_rank_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `sig_param` | declaration of a function `s<int>` with the type in a parameter; named in a default template argument of the candidate | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `sig_param_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `sig_param_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `sig_param_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `sig_member` | declaration of a member function template of an ordinary class | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `sig_member_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `sig_member_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `sig_member_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `sig_convfn` | declaration of a conversion function template | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `sig_convfn_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `sig_convfn_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `sig_convfn_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `sig_plain` | declaration of a converting constructor template; the candidate `hit(const B&,Co)` is an ordinary function | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `sig_plain_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `sig_plain_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `sig_plain_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `sig_fail` | declaration of a function; the candidate then fails to substitute, and does not lose on rank | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `sig_fail_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `sig_fail_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `sig_fail_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `sig_var` | declaration of a variable template with a dependent type, never defined | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `sig_var_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `sig_var_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `sig_var_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `defarg_auto` | default argument `af<T>()` of a function in the return type of the candidate | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `defarg_auto_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `defarg_auto_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `defarg_auto_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `defarg_direct` | default argument `X<T>::m`: no body between | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `defarg_direct_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `defarg_direct_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `defarg_direct_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `defarg_eval` | the same, and the later use is a real call | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `defarg_eval_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `defarg_eval_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `defarg_eval_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `defarg_member` | default argument of a converting constructor template; the candidate is ordinary | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `defarg_member_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `defarg_member_late` | the same, late | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `defarg_member_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `noexc` | exception specification of a function | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `noexc_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `noexc_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `noexc_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `noexc_member` | exception specification of a constructor template | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `noexc_member_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `noexc_member_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `noexc_member_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `concept_sat` | a satisfied concept as the constraint of the candidate | equal | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54 |
| `concept_sat_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 |
| `concept_sat_late` | the same, late | equal | - 27 27 → - 45 45 **changed** | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 45/45 |
| `concept_sat_late_ctl` | control: no overload in `acme` | equal | - 27 27 → - 27 27 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 27/45 |
| `concept_unsat` | an unsatisfied concept as the constraint | equal | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54 |
| `concept_unsat_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 |
| `concept_unsat_late` | the same, late | equal | - 27 27 → - 45 45 **changed** | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 45/45 |
| `concept_unsat_late_ctl` | control: no overload in `acme` | equal | - 27 27 → - 27 27 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 27/45 |
| `concept_requires` | a concept with a requires-expression, on a parameter `K auto` | equal | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54 |
| `concept_requires_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 |
| `concept_requires_late` | the same, late | equal | - 27 27 → - 45 45 **changed** | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 45/45 |
| `concept_requires_late_ctl` | control: no overload in `acme` | equal | - 27 27 → - 27 27 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 27/45 |
| `nsdmi` | default member initializer of a class template, inside a signature that both images form | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `nsdmi_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 |
| `nsdmi_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `nsdmi_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 |
| `enumdef` | definition of a scoped member enumeration of a class template | equal | 39 39 39 → 39 39 39 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54 |
| `enumdef_ctl` | control: no overload in `acme` | equal | 39 39 39 → 39 39 39 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57 |
| `enumdef_late` | the same, late | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |
| `enumdef_late_ctl` | control: no overload in `acme` | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 |

- `defarg_member`: nothing changes. No compiler instantiates the default argument of a constructor
  when it only checks the conversion.
- `enumdef`: g++ defines the enumeration together with its class, so it does not change; clang and the front
  end wait for the first use of an enumerator.
