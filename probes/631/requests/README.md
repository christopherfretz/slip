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
C++17, C++20 and C++23, with no `-O` flag; `-` is a standard the program is not written for,
`E` a compiler that refuses it. g++ is
14.2, clang 19.1, and the front end is Kiln at ec5500e90 used as a compiler.

The front end follows a Clang compatibility level, which it takes from the name of the compiler: 19 for `clang++-19`, 22 for `g++-14`,
`g++` and `clang++`. Both are given. In the text and in the log column "the front end" is level 22,
the one it has where the code is built with g++; level 19 is named where it differs. No clang 22 was at hand, so nothing here says what clang 22 does.

The front end's columns are no evidence for the start-up of a `static const int` member that is not constant-initialized: used as a
compiler it can give such a member its value early where g++ and clang do not (`late_constexpr_const`). "Wrong" is always read from
the values of g++ and clang.

`main` is an ordinary
`slip migrate run --from legacy --to acme` at ed4c90c1aa on `pre/`: whether it publishes the move, and the
exits of the published image with g++ and clang. It ran with `clang++-19` as the compiler in the compilation
database, so the front end was at level 19; every wrong pair was run again with `g++-14` there (level 22), given after "as g++". `ladders` is the same with
`--site-ladders --judge-rounds 10`. `namespaces` answers, by reading, whether a record of the associated
namespaces of each argument, in the order of the text, differs between the images: with the names as they are /
after `legacy` is read as `acme`. `n/a`: the changed name is not looked up by its arguments.

## A class asked for in a dropped candidate

`cf<int>` (constexpr, needs `C<int>` complete, and through it the body of `af<int>` and
`X<int>::m`) is named in `y`. After the move `hit(E)` meets one more candidate in `acme`.
Dropping it asks for `C<int>` too, in the initializer of `x`, before `a`. g++ makes the body of
`cf<int>` at the end of the unit, so the new request is its first one, and `X<int>::m` starts
before `a` (45) and not last (27). clang and the front end make `cf<int>` at once, so for them the
request is a repeat: the log has the difference only if repeats are rows.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `class_moved` | the ordinary function `hit(C<int>)`: the class is a parameter by value | differs: `C<int>` is asked for at `x` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same; as g++: the same | yes / no |
| `class_moved_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `class_moved_ref` | `hit(const C<int>&)`: a reference parameter | differs: `C<int>` is asked for at `x` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same; as g++: the same | yes / no |
| `class_moved_ref_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `class_moved_base` | `hit(D<int>)`, and `C<int>` is the base of `D<int>`; `cf<int>` asks for `D<int>` | differs: `D<int>` is asked for at `x`; the row of `C<int>` belongs to `D<int>` and is equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same; as g++: the same | yes / no |
| `class_moved_base_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `class_moved_ret` | a function template whose return type has `sizeof(C<int>)` | differs: `C<int>`, raised by the signature of `hit<E>` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same; as g++: the same | yes / no |
| `class_moved_ret_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `class_moved_call_ret` | a function template with `sizeof(mk<int>())`; `C<int>` is the return type of `mk<int>` | differs: the same | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same; as g++: the same | yes / no |
| `class_moved_call_ret_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `class_moved_da_tmpl` | a function template with `sizeof(C<int>)` in a default template argument | differs: see below | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same; as g++: the same | yes / no |
| `class_moved_da_tmpl_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `class_moved_da_fn` | a function template that calls `sz` in its return type; a default argument of `sz` has `sizeof(C<int>)` | differs: see below | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; ladders: the same; as g++: the same | yes / no |
| `class_moved_da_fn_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |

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

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `sig_rank` | declaration of a function: the candidate `hit<int>` itself has the return type `decltype(af<int>())`; it deduces and loses on rank | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `sig_rank_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `sig_rank_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `sig_rank_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `sig_param` | declaration of a function `s<int>` with the type in a parameter; named in a default template argument of the candidate | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `sig_param_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `sig_param_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `sig_param_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `sig_member` | declaration of a member function template of an ordinary class | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `sig_member_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `sig_member_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `sig_member_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `sig_convfn` | declaration of a conversion function template | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `sig_convfn_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `sig_convfn_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `sig_convfn_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `sig_plain` | declaration of a converting constructor template; the candidate `hit(const B&,Co)` is an ordinary function | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `sig_plain_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `sig_plain_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `sig_plain_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `sig_fail` | declaration of a function; the candidate then fails to substitute, and does not lose on rank | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `sig_fail_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `sig_fail_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `sig_fail_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `sig_var` | declaration of a variable template with a dependent type, never defined | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `sig_var_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `sig_var_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `sig_var_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `defarg_auto` | default argument `af<T>()` of a function in the return type of the candidate | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `defarg_auto_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `defarg_auto_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `defarg_auto_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `defarg_direct` | default argument `X<T>::m`: no body between | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `defarg_direct_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `defarg_direct_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `defarg_direct_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `defarg_eval` | the same, and the later use is a real call | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `defarg_eval_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `defarg_eval_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `defarg_eval_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `defarg_member` | default argument of a converting constructor template; the candidate is ordinary | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `defarg_member_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `defarg_member_late` | the same, late | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `defarg_member_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `noexc` | exception specification of a function | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `noexc_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `noexc_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `noexc_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `noexc_member` | exception specification of a constructor template | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `noexc_member_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `noexc_member_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `noexc_member_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `concept_sat` | a satisfied concept as the constraint of the candidate | equal | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `concept_sat_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `concept_sat_late` | the same, late | equal | - 27 27 → - 45 45 **changed** | - 45 45 → - 45 45 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 45/45; as g++: the same | yes / no |
| `concept_sat_late_ctl` | control: no overload in `acme` | equal | - 27 27 → - 27 27 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 27/45 | yes / no |
| `concept_unsat` | an unsatisfied concept as the constraint | equal | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `concept_unsat_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `concept_unsat_late` | the same, late | equal | - 27 27 → - 45 45 **changed** | - 45 45 → - 45 45 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 45/45; as g++: the same | yes / no |
| `concept_unsat_late_ctl` | control: no overload in `acme` | equal | - 27 27 → - 27 27 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 27/45 | yes / no |
| `concept_requires` | a concept with a requires-expression, on a parameter `K auto` | equal | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `concept_requires_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `concept_requires_late` | the same, late | equal | - 27 27 → - 45 45 **changed** | - 45 45 → - 45 45 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 45/45; as g++: the same | yes / no |
| `concept_requires_late_ctl` | control: no overload in `acme` | equal | - 27 27 → - 27 27 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | - 45 45 → - 45 45 | published, 27/45 | yes / no |
| `nsdmi` | default member initializer of a class template, inside a signature that both images form | equal | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `nsdmi_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `nsdmi_late` | the same, late | equal | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `nsdmi_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `enumdef` | definition of a scoped member enumeration of a class template | equal | 39 39 39 → 39 39 39 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `enumdef_ctl` | control: no overload in `acme` | equal | 39 39 39 → 39 39 39 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57 | yes / no |
| `enumdef_late` | the same, late | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 | yes / no |
| `enumdef_late_ctl` | control: no overload in `acme` | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 | yes / no |
| `enum_inclass` | the enumeration is defined inside its class | equal | 39 39 39 → 39 39 39 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `enum_inclass_ctl` | control: no overload in `acme` | equal | 39 39 39 → 39 39 39 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57 | yes / no |
| `enum_inclass_late` | the same, late | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 | yes / no |
| `enum_inclass_late_ctl` | control: no overload in `acme` | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 | yes / no |
| `enum_arg_class` | the candidate names `T::K::v`, and the argument is of type `H<int>*` | equal | 39 39 39 → 39 39 39 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `enum_arg_class_ctl` | control: no overload in `acme` | equal | 39 39 39 → 39 39 39 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57 | yes / no |
| `enum_arg_class_late` | the same, late | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 | yes / no |
| `enum_arg_class_late_ctl` | control: no overload in `acme` | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 | yes / no |
| `enum_nested` | the enumeration is a member of a nested class, defined outside both | equal | E E E → E E E | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, E/54; as g++: the same | yes / no |
| `enum_nested_ctl` | control: no overload in `acme` | equal | E E E → E E E | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, E/57 | yes / no |
| `enum_nested_late` | the same, late | equal | E E E → E E E | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, E/45 | yes / no |
| `enum_nested_late_ctl` | control: no overload in `acme` | equal | E E E → E E E | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, E/45 | yes / no |

- `defarg_member`: nothing changes. No compiler instantiates the default argument of a constructor
  when it only checks the conversion.
- `enumdef`: g++ defines the enumeration together with its class, so it does not change; clang and the front
  end wait for the first use of an enumerator. No form was found in which g++ has a step of its own for an
  enumeration: inside its class it is the same, and in a nested class, or defined after its class was
  completed, g++ 14 refuses the program (`E`), because it never sees the enumerators.

## How far a dropped candidate is tried (A5)

The candidate is a template, `hit<int>`, unless the line says otherwise. It holds something that fails
and something that needs the body of `af<int>`. Whoever asks for the need changes: 30 to 39 with g++,
57 to 54 with clang and the front end, as above. "Asked for by" is read from these values. A need
that the front end does not ask for is in no log of its own, so where g++ or clang asks for it, the log is equal
and the exit changes.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `ext_da_fail_need` | default template arguments: failure, need | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_da_need_fail` | the other order | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `ext_par_fail_need` | parameters: failure, need | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_par_need_fail` | the other order | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `ext_ret_need_par_fail` | need in the return type, failure in a parameter | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `ext_ret_fail_par_need` | the exchange | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_tret_need_par_fail` | need in a trailing return type, failure in a parameter | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_tret_fail_par_need` | the exchange | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `ext_da_fail_ret_need` | failure in a default template argument, need in the return type | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_args_fail_need` | arguments of one template-id: failure, need | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_args_need_fail` | the other order | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `ext_conv_fail_da_need` | a parameter that no conversion reaches, not dependent; need in a default template argument | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `ext_conv_fail_ret_need` | the same; need in the return type | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_conv_fail_par_need` | the same; need in a later parameter | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_conv_fail_constraint_need` | the same; need in the constraint | asked for by none. Equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `ext_ded_fail_da_need` | deduction fails; need in a default template argument | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_arity_da_need` | too few arguments; the same need | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_expr_fail_need` | one expression, `failure , need` | asked for by g++. **Equal**; tier 2: `hit<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `ext_expr_need_fail` | `need , failure` | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `ext_call_fail_need` | arguments of a call: failure, need | asked for by g++. **Equal**; tier 2: `hit<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `ext_plus_fail_need` | operands of `+`: failure, need | asked for by g++. **Equal**; tier 2: `hit<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `ext_cond_fail_need` | `?:` with the failure in the second operand | asked for by g++. **Equal**; tier 2: `hit<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `ext_brace_fail_need` | a braced list: failure, need | asked for by g++. **Equal**; tier 2: `hit<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `ext_sizeof_fail_need` | `sizeof(failure)+sizeof(need)` | asked for by g++. **Equal**; tier 2: `hit<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `ext_comma_nocall_fail_need` | the failure is a call with no function to call | asked for by g++. **Equal**; tier 2: `hit<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `ext_comma_class_fail_need` | the need is a class completion, `W<T>()` | asked for by g++. **Equal**; tier 2: `hit<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `ext_comma_var_fail_need` | the need is `X<T>::m` itself | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `ext_requires_fail_need` | two requirements of a requires-expression: failure, need | asked for by none. Equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `ext_requires_two_params` | failure in its parameter, need in a requirement | asked for by none. Equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `ext_constraint_conj` | constraint `false && need` | asked for by none. Equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `ext_constraint_disj` | constraint `true || need` | asked for by none. Equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `ext_constraint_da_need` | unsatisfied constraint; need in a default template argument | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `ext_constraint_ret_need` | unsatisfied constraint; need in the return type | asked for by clang. **Equal**; tier 2: `hit<int>` is asked for. At level 19 it differs: body of `af<int>` | - 30 30 → - 30 30 | - 57 57 → - 54 54 **changed** | - 57 57 → - 57 57 | - 57 57 → - 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `ext_constraint_par_need` | the same; need in a parameter | asked for by clang. **Equal**; tier 2: `hit<int>` is asked for. At level 19 it differs: body of `af<int>` | - 30 30 → - 30 30 | - 57 57 → - 54 54 **changed** | - 57 57 → - 57 57 | - 57 57 → - 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `ext_concept_ret_need` | the same with a concept | asked for by clang. **Equal**; tier 2: `hit<int>` is asked for. At level 19 it differs: body of `af<int>` | - 30 30 → - 30 30 | - 57 57 → - 54 54 **changed** | - 57 57 → - 57 57 | - 57 57 → - 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `ext_concept_typepar_ret_need` | the concept as `template<Kn T>` | asked for by clang. **Equal**; tier 2: `hit<int>` is asked for. At level 19 it differs: body of `af<int>` | - 30 30 → - 30 30 | - 57 57 → - 54 54 **changed** | - 57 57 → - 57 57 | - 57 57 → - 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `ext_concept_auto_ret_need` | the concept as `Kn auto`, need in the trailing return type | asked for by clang. **Equal**; tier 2: `hit<int>` is asked for. At level 19 it differs: body of `af<int>` | - 30 30 → - 30 30 | - 57 57 → - 54 54 **changed** | - 57 57 → - 57 57 | - 57 57 → - 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `ext_trailing_requires_ret_need` | the constraint after the parameters | asked for by clang. **Equal**; tier 2: `hit<int>` is asked for. At level 19 it differs: body of `af<int>` | - 30 30 → - 30 30 | - 57 57 → - 54 54 **changed** | - 57 57 → - 57 57 | - 57 57 → - 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `ext_concept_class_need` | the need is a class completion in a parameter | asked for by clang. **Equal**; tier 2: `hit<int>` is asked for. At level 19 it differs: body of `af<int>` | - 30 30 → - 30 30 | - 57 57 → - 54 54 **changed** | - 57 57 → - 57 57 | - 57 57 → - 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `ext_plain_need_fail` | ordinary candidate `hit(const B&,Co,No)`: need in the conversion to `Co`, then a parameter that no conversion reaches | asked for by all three. Differs: body of `af<int>`, raised by the declaration of `s<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `ext_plain_fail_need` | the other order | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |

- g++ goes on in the same expression after a failed operand; clang and the front end stop there. A failure
  in another template argument, parameter or requirement stops all three.
- clang 19 substitutes the type of the candidate before it looks at the constraints, g++ after. At level 22 the
  front end does not ask; at level 19 it does, like clang 19.
- For the rest all three stop at the same place.
- In all of these the front end does ask for `hit<int>`, so a tier 2 log has a row, if a row is written also
  when the substitution fails and also when the constraint is not satisfied.

## A candidate behind a perfect match (A5)

The owned code has its own `hit`, an ordinary function that needs no conversion. The candidate in `acme`
is a template with the need, and can only lose. g++ then does not try templates at all, clang 19 does. At level 22 the front end does not ask; at
level 19 it does, like clang 19.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `ext_perfect_da_need` | `inline int hit(E,int)`, need in a default template argument | asked for by clang. **Equal**; tier 2: no row, the candidate is not tried. At level 19 it differs: body of `af<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `ext_perfect_ret_need` | the same, need in the return type | asked for by clang. **Equal**; tier 2: no row, the candidate is not tried. At level 19 it differs: body of `af<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `perfect_rref` | `hit(E&&,int)` | asked for by clang. **Equal**; tier 2: no row, the candidate is not tried. At level 19 it differs: body of `af<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `perfect_lval_ref` | `hit(E&,int)`, the argument is an object | asked for by clang. **Equal**; tier 2: no row, the candidate is not tried. At level 19 it differs: body of `af<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `perfect_default` | `hit(E,int,int=0)` | asked for by clang. **Equal**; tier 2: no row, the candidate is not tried. At level 19 it differs: body of `af<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `perfect_ellipsis` | `hit(E,int,...)` | asked for by clang. **Equal**; tier 2: no row, the candidate is not tried. At level 19 it differs: body of `af<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `perfect_global` | `hit(NS::E,int)` outside the namespace | asked for by clang. **Equal**; tier 2: no row, the candidate is not tried. At level 19 it differs: body of `af<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `perfect_qualified` | called as `NS::hit(NS::E{},0)`; after the move the same name finds the candidate | asked for by clang. **Equal**; tier 2: no row, the candidate is not tried. At level 19 it differs: body of `af<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | n/a |
| `perfect_op` | `operator+(E,int)` | asked for by clang. **Equal**; tier 2: no row, the candidate is not tried. At level 19 it differs: body of `af<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `perfect_cref` | `hit(const E&,int)`, a temporary | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `perfect_lval_cref` | the same, an object | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `perfect_int_cref` | `hit(E,const int&)` | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `perfect_conv` | `hit(E,long)`: a conversion | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `perfect_base` | `hit(const B&,int)`: the base | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `ext_perfect_plain_need` | `hit(E,int)`, and the candidate is the ordinary function `hit(const B&,Co)` | asked for by all three. Differs: body of `af<int>`, raised by the declaration of `s<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |

At level 22 the log is equal at both tiers: the front end does nothing for the
candidate that a row could show, except that lookup met it. The match must be perfect for that; a
`const E&` for an object or a temporary that is not const is not. Whether g++ and the front end agree in every
form is not shown, only in these.

## Something that one compiler evaluates by itself (A6)

`k<T>()` is constexpr and its body asks for the body of `af<T>`. The candidate `hit<int>` mentions it in an
operand that does not need its value, or only one compiler takes its value.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `fold_arg` | `k<T>()` as a template argument | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_array_bound` | as an array bound | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_cond_dead` | `true?1:k<T>()` | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_cond_dead_dep` | the same with a dependent condition | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_or_dead` | `true||k<T>()` | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_cond_dead_var` | `true?1:X<T>::m` | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_addr` | `&k<T>!=nullptr` | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_addr_var` | `&X<T>::m!=nullptr` | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_body_dead` | `kk<T>()` whose body returns `true?1:k<T>()` | asked for by clang and the front end. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `fold_body_dead_ret` | `k<T>()` after a `return` that is taken | asked for by clang and the front end. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `fold_body_addr` | the body takes the address of `k<T>` | asked for by clang and the front end. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `fold_body_discarded` | `k<T>()` in a discarded branch | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_sizeof_call` | `sizeof(k<T>())` as a template argument | asked for by g++. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `fold_sizeof_call_ret` | the same as an array bound in the return type | asked for by g++. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `fold_sizeof_call_par` | the same in a parameter | asked for by g++. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `fold_sizeof_call_type` | the same as an argument of a class template | asked for by g++. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `fold_sizeof_call_plus` | `sizeof(k<T>()+0)` | asked for by g++. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `fold_sizeof_concept` | `requires (sizeof(k<T>())>0)` | asked for by g++. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | - 30 30 → - 39 39 **changed** | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 39/57; as g++: the same | yes / no |
| `fold_sizeof_member` | `k` is a static member function of a class template | asked for by g++. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `fold_sizeof_tmember` | a member function template | asked for by g++. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `fold_sizeof_conv` | a conversion function, `sizeof(0+S<T>())` | asked for by g++. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `fold_sizeof_ctor` | a constructor template | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_sizeof_nonconstexpr` | `k` is not constexpr | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_sizeof_const` | `sizeof(kv<T>)`, a constexpr variable that `k<T>()` initializes | asked for by the front end. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 30/57 | yes / no |
| `fold_sizeof_addr` | `sizeof(&k<T>)` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_alignof_type` | `alignof(decltype(k<T>()))` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_noexcept_call` | `noexcept(k<T>())` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_noexcept_operator_not` | `!noexcept(k<T>())` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_decltype_call` | `decltype(k<T>())` in the return type | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_decltype_arg` | in a default template argument | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_requires_call` | `requires{ k<T>(); }` | asked for by none. Equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `fold_narrow` | `decltype(char{k<T>()})` in the return type | asked for by g++ and clang. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_da` | in a default template argument | asked for by g++ and clang. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_sizeof` | `sizeof(char{k<T>()})` | asked for by g++ and clang. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_requires` | `requires{ char{k<T>()}; }` | asked for by g++ and clang. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_agg` | `decltype(G{k<T>()})`, `G` has a member `char` | asked for by g++ and clang. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_ctor` | `G` has a constructor from `char` | asked for by g++ and clang. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_float` | `float{k<T>()}` | asked for by g++ and clang. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_unsigned` | `unsigned{k<T>()}` | asked for by g++ and clang. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_wide` | `long{k<T>()}`: not narrowing | asked for by g++ and clang. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/54; as g++: the same | yes / no |
| `fold_init_list` | `decltype(qp({k<T>()}))` with `qp(char)` | asked for by g++ and clang. **Equal**; tier 2: the declaration of `k<int>` is asked for, by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_evaluated` | `char{k<T>()}` as a template argument | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_var` | `decltype(char{X<T>::m})` | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_narrow_agg_var` | `decltype(G{X<T>::m})` | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `fold_new` | `decltype(new int[k<T>()])` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_new_var` | `decltype(new int[X<T>::m])` | asked for by g++ and the front end. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/57; as g++: the same | yes / no |
| `fold_shift` | `decltype(1<<k<T>())` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_div` | `decltype(1/k<T>())` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_div_var` | `decltype(1/X<T>::m)` | asked for by the front end. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 30/57 | yes / no |
| `fold_enum` | `static_cast<En>(k<T>())` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_null` | `qp(k<T>())` with `qp(void*)` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_sizeof_var` | `sizeof(X<T>::m)` | asked for by the front end. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 30/57 | yes / no |
| `fold_noexcept_var` | `noexcept(X<T>::m)` | asked for by the front end. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 30/57 | yes / no |
| `fold_decltype_var` | `decltype(X<T>::m)` | asked for by the front end. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 30/57 | yes / no |
| `fold_decltype_var_sum` | `decltype(X<T>::m+1)` | asked for by the front end. Differs: body of `af<int>`, raised by `hit<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 30/57 | yes / no |
| `fold_noexcept_spec` | `noexcept(k<T>()!=0)` on the candidate | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_default_arg_unused` | a default argument `k<T>()` of the candidate | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `fold_explicit` | ordinary candidate `hit(const B&,Ce)`; `Ce` has a constructor template `explicit(k<T>()>0)` | asked for by all three. Differs: body of `af<int>`, raised by `hit<int>` | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |

- g++ makes the body of a constexpr function that is called in a `sizeof` in a template; clang and the front
  end do not. It does not do so in `decltype`, `noexcept` or `requires`.
- Narrowing in braces inside an unevaluated operand (`fold_narrow*`, `fold_init_list`): g++ and clang evaluate
  `k<int>()` to know whether the braces are valid. The front end does not make the body, takes the value for
  unknown, and drops the candidate as invalid. That is a defect of its own:
  `template<class T> constexpr int five(){ return 5; } decltype(char{five<int>()}) c;` is valid with g++ and
  clang and is refused by it.
- The front end defines a const variable that is only named in an unevaluated operand
  (`fold_sizeof_var`, `fold_decltype_var*`, `fold_noexcept_var`, `fold_div_var`, `fold_sizeof_const`), g++ and clang do not.
  Such a row refuses a right program.

## An ordinary candidate that may ask for a class

The candidates are ordinary functions, `C<int>` has no constructor template, and `C<int>` needs the body of
`af<int>`. The question is which conversions ask for `C<int>`.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `conv_val` | `hit(const B&,C<int>)` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_cref` | `const C<int>&` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_rref` | `C<int>&&` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_lref` | `C<int>&`: a temporary cannot bind | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_vref` | `const volatile C<int>&` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_ptr` | `C<int>*` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_arity` | too few arguments | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_arity_less` | too many arguments | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_fail_first` | `(No,C<int>)`: the first conversion fails | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_fail_mid` | `(const B&,No,C<int>)` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_fail_last` | `(const B&,C<int>,No)`: the last one fails | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_explicit_ret` | `C<int>` is the return type only | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_first_val` | `(C<int>,int)`: from `E` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_first_lref` | `(C<int>&,int)`, a temporary | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_first_lref_lv` | the same, an object | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_eptr_val` | `C<int>` from `E*` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_eptr_ptr` | `C<int>*` from `E*` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_eptr_ptrref` | `C<int>*&` from `E*` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_memptr` | `int C<int>::*` from `int E::*` | asked for by clang and the front end. Differs: class `C<int>`, raised by the check at `x` | 39 39 39 → 39 39 39 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_perfect` | behind a perfect `hit(E,int)` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_perfect_first` | the same, `(C<int>,int)` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_null` | from `nullptr` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_braces` | from `{}` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_braces_array` | `const C<int>(&)[1]` from `{0}` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_braces_ptr` | `C<int>*` from `{}` | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_fnptr` | `C<int>(*)()` from a function | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_fnptr_param` | `int(*)(C<int>)` from a function | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_overset` | the same from an overload set | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_op_eq` | `operator==(const B&,C<int>)` for `E{}==0` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_op_eq_rev` | `operator==(C<int>,const B&)` for `E{}==0`: reversed since C++20 | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_op_eq_rev_ne` | the same with an `operator!=` beside it | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_op_ne_eq` | `operator==(const B&,C<int>)` for `E{}!=0` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 30 39 39 **changed** | 57 57 57 → 57 54 54 **changed** | 57 57 57 → 57 54 54 **changed** | 57 57 57 → 57 54 54 **changed** | 17: published, 30/57; 20: published, 39/54; 23: published, 39/54; as g++: the same | yes / no |
| `conv_op_ne_rev` | `operator==(C<int>,const B&)` for `E{}!=0` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 30 39 39 **changed** | 57 57 57 → 57 54 54 **changed** | 57 57 57 → 57 54 54 **changed** | 57 57 57 → 57 54 54 **changed** | 17: published, 30/57; 20: published, 39/54; 23: published, 39/54; as g++: the same | yes / no |
| `conv_op_builtin` | `operator+` for an `E` that converts to `int` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_op_comma` | `operator,` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_op_andand` | `operator&&` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_op_addr` | `operator&(C<int>)` | asked for by all three. Differs: class `C<int>`, raised by the check at `x` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_template_nondep` | function template `hit(C<int>,T)`, not an ordinary one | asked for by all three. Differs: class `C<int>`, raised by the check of `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_template_nondep_late` | `hit(const B&,T,C<int>)` | asked for by all three. Differs: class `C<int>`, raised by the check of `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `conv_template_ded_fail` | `hit(C<int>,T*)`: deduction fails | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `conv_template_ded_ptr` | `hit(const C<T>&,int)`: deduction fails | asked for by none. Equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |

All three agree in every line, but for `conv_memptr`: g++ completes the class already when the type
`int C<int>::*` is written in `dep/d.h`.

## The value of an argument (A6)

An ordinary candidate, and the argument is `k<int>()`, in the body of an inline function, before `a`. Would g++
make the body of `k<int>` to check a conversion of its value? It does not.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `arg_narrow_char` | `hit(const B&,char)` from `{k<int>()}` | asked for by none. Equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `arg_narrow_agg` | an aggregate with a member `char` | asked for by none. Equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `arg_narrow_array` | `const char(&)[1]` | asked for by none. Equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `arg_ptr` | `void*` from `k<int>()` | asked for by none. Equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `arg_enum` | an enumeration | asked for by none. Equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |

## The same declarations found in another order (A13)

`beta` and `acme` each have an ordinary candidate, one asks for `C<long>`, the other for `C<int>`. Both
are dropped. The call has an argument of `acme` and one of `beta` besides that of the owned type, so both candidates are found
in both images: the found set is equal, and no declaration moves. But before the move the owned type stands for `legacy`, and after it for
`acme`, so a compiler may meet `acme` earlier. 57 to 54 is long, int to int, long.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `order_gfe` | arguments `G{},F{},E{},0` | **Equal** at both tiers | 57 57 57 → 54 54 54 **changed** | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_gfe_template` | the same, both candidates are templates | **Equal** at both tiers | 57 57 57 → 54 54 54 **changed** | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_gfe_ctl` | control: `beta` has no candidate | equal | 39 39 39 → 39 39 39 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54 | yes / no, but two become one |
| `order_two_fge` | arguments `Tu<F,G>{},E{},0` | **Equal** at both tiers | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 54/57; as g++: the same | yes / no, but two become one |
| `order_two_fge_template` | the same, both candidates are templates | **Equal** at both tiers | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 54/57; as g++: the same | yes / no, but two become one |
| `order_two_fge_ctl` | control: `beta` has no candidate | equal | 39 39 39 → 39 39 39 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54 | yes / no, but two become one |
| `order_basearg` | argument `W<G>{}`; `W` is owned and has the base `F` | **Equal** at both tiers | 57 57 57 → 54 54 54 **changed** | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_basearg_template` | the same, both candidates are templates | **Equal** at both tiers | 57 57 57 → 54 54 54 **changed** | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_basearg_ctl` | control: `beta` has no candidate | equal | 39 39 39 → 39 39 39 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54 | yes / no, but two become one |
| `order_fn_egf` | argument `E(*)(G,F)` | **Equal** at both tiers | 54 54 54 → 54 54 54 | 57 57 57 → 54 54 54 **changed** | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_fn_egf_template` | the same, both candidates are templates | **Equal** at both tiers | 54 54 54 → 54 54 54 | 57 57 57 → 54 54 54 **changed** | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_fn_egf_ctl` | control: `beta` has no candidate | equal | 39 39 39 → 39 39 39 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54 | yes / no, but two become one |
| `order_mfn_egf` | argument `E(G::*)(F)` | **Equal** at both tiers | 54 54 54 → 54 54 54 | 57 57 57 → 54 54 54 **changed** | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_mfn_egf_template` | the same, both candidates are templates | **Equal** at both tiers | 54 54 54 → 54 54 54 | 57 57 57 → 54 54 54 **changed** | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_mfn_egf_ctl` | control: `beta` has no candidate | equal | 39 39 39 → 39 39 39 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54 | yes / no, but two become one |
| `order_efg` | arguments `E{},F{},G{},0` | the two rows change places | 54 54 54 → 54 54 54 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_list_efg` | argument `Tu<E,F,G>{}` | the two rows change places | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_base` | argument of an owned class with the bases `F`, `G` | the two rows change places | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_nest_eg` | argument `W<Tu<F,G>>{}`, `W` is owned | the two rows change places | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_fn_gef` | argument `G(*)(E,F)` | the two rows change places | 57 57 57 → 54 54 54 **changed** | 54 54 54 → 54 54 54 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 54/54; as g++: the same | yes / no, but two become one |
| `order_feg` | arguments `F{},E{},G{},0` | equal | 54 54 54 → 54 54 54 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 54/57 | yes / no, but two become one |

- Each compiler has an order of its own for the associated namespaces, also with nothing renamed (compare
  the values before the move). `order_feg` changes with none.
- In the first five the front end tries both candidates in an order that does not change, so nothing it could write
  down changes: neither its requests nor the declarations it finds, nor their order. In the next five its order changes.
- By reading: the associated namespaces of each argument are the same on both sides once `legacy` is
  read as `acme`. What differs is that `legacy` and `acme`, both associated with one call before the move, are one namespace after it.

## Other lookups that find one more declaration

The candidate is the ordinary `hit(const B&,C<int>)` (or `begin(C<int>)`), found in another way than by the arguments of a call
in ordinary code.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `lookup_qualified` | the name `NS::hit` | differs: class `C<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | n/a |
| `lookup_qualified_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | n/a |
| `lookup_unqualified` | `hit(B{},0)` inside the owned namespace: `acme` has a using-declaration for the outer `hit`, and one more | differs: class `C<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | n/a |
| `lookup_unqualified_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | n/a |
| `lookup_directive` | `hit(B{},0)` after `using namespace NS;` | differs: class `C<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | not published, rc 0; as g++: the same | no / no |
| `lookup_directive_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | not published, rc 0 | no / no |
| `lookup_range` | `begin` for a range-based `for` | differs: class `C<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lookup_range_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `lookup_instantiation` | a dependent call in the body of a read-only function template | differs: class `C<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lookup_instantiation_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `lookup_signature` | a dependent call in the signature of a read-only function template | differs: class `C<int>` is asked for | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lookup_signature_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |

`main` does not publish the image of `lookup_directive`.

## A changed lookup inside a candidate that is not taken equally far

Both images try a read-only function template `probe`, and lookup of `probe` finds the same in both. Inside it
is a dependent call `hit(T(),0)`, and only that lookup finds one more declaration after the move. One compiler comes as
far as this lookup, by one of the differences above; the front end at level 22 does not, as read from its exit, which
does not change (it was not traced). So a record of what its lookups find is
equal, and its log is equal at both tiers: it asks for the same steps of `probe` in both images.

In `hidden_perfect`, `hidden_perfect_adl` and `hidden_constraint`: at level 22 the front end does not ask; at level 19 it does,
like clang 19. The other four are the same at both levels.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `hidden_failure` | the return type of `probe` is `decltype(failure , hit(T(),0))`: g++ goes on after the failure | **Equal** at both tiers | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `hidden_failure_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `hidden_failure_call` | the failure is in a call argument before it | **Equal** at both tiers | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `hidden_failure_call_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `hidden_perfect_adl` | `probe` stands behind a perfect match, `hit(T(),0)` is in its return type | **Equal** at both tiers. At level 19 it differs: class `C<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `hidden_perfect_adl_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `hidden_perfect` | the same, `probe` by a qualified name | **Equal** at both tiers. At level 19 it differs: class `C<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 54 54 54 **changed** | published, 30/54; as g++: the same | n/a |
| `hidden_perfect_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | n/a |
| `hidden_constraint` | `probe` has an unsatisfied constraint, `hit(T(),0)` is in its return type | **Equal** at both tiers. At level 19 it differs: class `C<int>` | - 30 30 → - 30 30 | - 57 57 → - 54 54 **changed** | - 57 57 → - 57 57 | - 57 57 → - 54 54 **changed** | published, 30/54; as g++: the same | yes / no |
| `hidden_constraint_ctl` | control: no candidate in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `hidden_sizeof` | `hit(T(),0)` is in the body of a constexpr function that `probe` calls in `sizeof` | **Equal** at both tiers | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/57; as g++: the same | yes / no |
| `hidden_sizeof_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `hidden_braces` | the same in `decltype(long{k<T>()})` | **Equal** at both tiers | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 39/54; as g++: the same | yes / no |
| `hidden_braces_ctl` | control: no candidate in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |

## Destructors only (A8)

`X<int>::m`, `X<long>::m` and `a` are initialized by constants and have a destructor that acts. What
start-up does is to register them; the exit is the order in which the destructors run, in base 4 (`a` is 2, int 1,
long 3).

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `dtor_var` | the candidate names `X<T>::m` | differs: `X<int>::m`, raised by `hit<int>` | 30 30 30 → 57 57 57 **changed** | 39 39 39 → 45 45 45 **changed** | 39 39 39 → 45 45 45 **changed** | 39 39 39 → 45 45 45 **changed** | published, 57/45; as g++: the same | yes / no |
| `dtor_var_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 39 39 39 → 39 39 39 | 39 39 39 → 39 39 39 | 39 39 39 → 39 39 39 | published, 30/39 | yes / no |
| `dtor_var_late` | the same, late | differs: `X<int>::m`, raised by `hit<int>` | 30 30 30 → 57 57 57 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 57/57; as g++: the same | yes / no |
| `dtor_var_late_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `dtor_class` | ordinary candidate `hit(const B&,C<int>)` | differs: class `C<int>` | 30 30 30 → 57 57 57 **changed** | 39 39 39 → 45 45 45 **changed** | 39 39 39 → 45 45 45 **changed** | 39 39 39 → 45 45 45 **changed** | published, 57/45; as g++: the same | yes / no |
| `dtor_class_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 39 39 39 → 39 39 39 | 39 39 39 → 39 39 39 | 39 39 39 → 39 39 39 | published, 30/39 | yes / no |
| `dtor_class_late` | the same, late | differs: class `C<int>` | 30 30 30 → 57 57 57 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 57/57; as g++: the same | yes / no |
| `dtor_class_late_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `dtor_step` | a default argument that both images use | **Equal**; tier 2: the default argument | 30 30 30 → 57 57 57 **changed** | 39 39 39 → 45 45 45 **changed** | 39 39 39 → 45 45 45 **changed** | 39 39 39 → 45 45 45 **changed** | published, 57/45; as g++: the same | yes / no |
| `dtor_step_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 39 39 39 → 39 39 39 | 39 39 39 → 39 39 39 | 39 39 39 → 39 39 39 | published, 30/39 | yes / no |
| `dtor_step_late` | the same, late | **Equal**; tier 2: the default argument | 30 30 30 → 57 57 57 **changed** | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 57/57; as g++: the same | yes / no |
| `dtor_step_late_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |

The same as with initializers. A gate that counts only dynamic initializers would not see these.

What is to refuse them, by the rule as designed (not in `main` at ed4c90c1aa, not run): the start-up gate. The unit has an instantiated
variable whose start-up is not certainly empty (here a registered destructor) and at least two start-up actions, and the move edits it.

## Implicit members of an ordinary class (A9)

`M` is an ordinary class with a member `Qm<int>`, whose members ask for the body of `af<int>`.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `implicit_noexc` | `noexcept(M())`: the exception specification of the implicit constructor | **Equal**; tier 2: the exception specification of `M::M` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `implicit_noexc_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `implicit_noexc_late` | the same, late | **Equal**; tier 2: the exception specification of `M::M` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `implicit_noexc_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `implicit_dtor` | the same for the implicit destructor | **Equal**; tier 2: the exception specification of `M::~M` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `implicit_dtor_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `implicit_dtor_late` | the same, late | **Equal**; tier 2: the exception specification of `M::~M` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `implicit_dtor_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `implicit_ctor` | `M().q.i` as a template argument: the implicit constructor is defined and evaluated | differs: body of `M::M`, raised by `hit<M>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `implicit_ctor_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `implicit_ctor_late` | the same, late | differs: body of `M::M`, raised by `hit<M>` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `implicit_ctor_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `implicit_copy` | a copy of `M`; the constructor template of its member asks for the body of `af<int>` | equal | 39 39 39 → 39 39 39 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54 | yes / no |
| `implicit_copy_ctl` | control: no overload in `acme` | equal | 39 39 39 → 39 39 39 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54 | yes / no |
| `implicit_copy_late` | the same, late | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 | yes / no |
| `implicit_copy_late_ctl` | control: no overload in `acme` | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 | yes / no |
| `implicit_plain` | ordinary candidate `hit(const B&,M)`, the same member | equal | 39 39 39 → 39 39 39 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54 | yes / no |
| `implicit_plain_ctl` | control: no overload in `acme` | equal | 39 39 39 → 39 39 39 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54 | yes / no |
| `implicit_plain_late` | the same, late | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 | yes / no |
| `implicit_plain_late_ctl` | control: no overload in `acme` | equal | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45 | yes / no |
| `implicit_braces` | ordinary candidate `hit(const B&,M)` from `{}` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `implicit_braces_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `implicit_braces_late` | the same, late | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `implicit_braces_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |

- The implicit member is no instantiation, but its exception specification is found once, at the first question.
- `implicit_copy`, `implicit_plain`: the overload resolution for the implicit copy is made where `M` is
  defined, in all three compilers, so nothing is left to move. `implicit_braces`: a conversion from `{}` does not ask.

## Virtual functions (A11)

`Vt<int>` and `Vt<long>` have a virtual function whose body needs `X<int>::m` or `X<long>::m`. In `vtable_two_*` both are used
later, `Vt<long>` first. 6 is int before long, 9 the other way.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `vtable_two_ordinary` | ordinary candidate `hit(const B&,Vt<int>)` | differs: class `Vt<int>` | 6 6 6 → 9 9 9 **changed** | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9; as g++: the same | yes / no |
| `vtable_two_ordinary_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `vtable_two_class` | `sizeof(Vt<T>)` | differs: class `Vt<int>` | 6 6 6 → 9 9 9 **changed** | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9; as g++: the same | yes / no |
| `vtable_two_class_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `vtable_two_uneval` | `decltype(Vt<T>())` | differs: class `Vt<int>` | 6 6 6 → 9 9 9 **changed** | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9; as g++: the same | yes / no |
| `vtable_two_uneval_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `vtable_two_eval` | `Vt<T>().g()` as a template argument: the constructor is evaluated | differs: class `Vt<int>` and the body of its constructor | 6 6 6 → 9 9 9 **changed** | 9 9 9 → 6 6 6 **changed** | 9 9 9 → 6 6 6 **changed** | 9 9 9 → 6 6 6 **changed** | published, 9/6; as g++: the same | yes / no |
| `vtable_two_eval_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `vtable_two_constobj` | the address of a constexpr variable of type `Vt<T>` | differs: the variable, raised by `hit<int>` | 6 6 6 → 9 9 9 **changed** | 9 9 9 → 6 6 6 **changed** | 9 9 9 → 6 6 6 **changed** | 9 9 9 → 6 6 6 **changed** | published, 9/6; as g++: the same | yes / no |
| `vtable_two_constobj_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `vtable_two_body` | the address of a function whose body has a `Vt<T>` | differs: the body | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `vtable_two_body_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `vtable_two_step` | as `_eval`, in a signature that both images form | **Equal**; tier 2: the declaration of `s<int>` | 6 6 6 → 9 9 9 **changed** | 9 9 9 → 6 6 6 **changed** | 9 9 9 → 6 6 6 **changed** | 9 9 9 → 6 6 6 **changed** | published, 9/6; as g++: the same | yes / no |
| `vtable_two_step_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `vtable_two_step_class` | as `_class`, in such a signature | **Equal**; tier 2: the declaration of `s<int>` | 6 6 6 → 9 9 9 **changed** | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9; as g++: the same | yes / no |
| `vtable_two_step_class_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `vtable` | one class, `Vt<T>().g()`; the later need is direct | differs: class `Vt<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `vtable_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `vtable_late` | the same, late | differs: class `Vt<int>` | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `vtable_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `vtable_step` | the same in a signature that both images form | equal; tier 2: the declaration of `s<int>` | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `vtable_step_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `vtable_step_late` | the same, late | equal; tier 2: the declaration of `s<int>` | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `vtable_step_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |
| `vtable_queue` | one class; the other need is in the body of an ordinary instantiated function | differs: class `Vt<int>` | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9 | yes / no |
| `vtable_queue_ctl` | control: no overload in `acme` | equal | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9 | yes / no |
| `vtable_dtor` | `noexcept(Vt<T>())`; the exception specification of a virtual destructor asks for the body of `af<int>` | differs: class `Vt<int>`, raised by `hit<int>` | 30 30 30 → 39 39 39 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | 57 57 57 → 54 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `vtable_dtor_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | 57 57 57 → 57 57 57 | published, 30/57 | yes / no |
| `vtable_dtor_late` | the same, late | differs: class `Vt<int>`, raised by `hit<int>` | 27 27 27 → 45 45 45 **changed** | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 45/45; as g++: the same | yes / no |
| `vtable_dtor_late_ctl` | control: no overload in `acme` | equal | 27 27 27 → 27 27 27 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | 45 45 45 → 45 45 45 | published, 27/45 | yes / no |

- g++ takes the bodies of the virtual functions in the order in which the classes are completed. `vtable_two_ordinary`
  needs no more than an ordinary overload that takes such a class by value.
- clang and the front end take them in the order in which the constructors are defined.
- With one such class nothing changes: the bodies come after everything else that waits.

## Spelling (A12)

No name of the program but that of the owned namespace changes, and nothing in `acme` is found. 16 variables that
are initialized at start-up: static data members, variable templates, virtual functions, an inline and a static variable.
`third/` has one more name.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `spelling` | the name of the namespace | equal | 56 56 56 → 56 56 56 | 61 61 61 → 61 61 61 | 159 159 159 → 159 159 159 | 159 159 159 → 159 159 159 | published, 56/61 | yes / no |
| `order_unchanged` | the same; two `static const` members and two variable templates named in the body of `rd` | equal | 78 78 78 → 78 78 78 | 27 27 27 → 27 27 27 | 39 39 39 → 39 39 39 | 39 39 39 → 39 39 39 | published, 78/27; as g++: the same | yes / no |
| `order_unchanged_ctl` | control: the members are not `const` | equal | 78 78 78 → 78 78 78 | 78 78 78 → 78 78 78 | 78 78 78 → 78 78 78 | 78 78 78 → 78 78 78 | published, 78/78; as g++: the same | yes / no |

The program was also run with 40 names of 1 to 59 characters, at C++17 and C++23, with `-O0` and `-O2`, printing the order: one
order per compiler. The order does not follow the name here. Not tried: link-time optimization, an option or a linker
script that sorts sections by name.

The front end and clang have different orders in `spelling`, in both images alike. `order_unchanged` is that program reduced:
`template<class T> int rd(){ return vt<T>+X<T>::m; }` with a `static const int m`, used as `rd<char>()+rd<int>()`. The rename changes
nothing, and three compilers have three orders, at C++17, C++20 and C++23:

- g++ (78): `vt<char>`, `X<char>::m`, `vt<int>`, `X<int>::m`.
- clang (27): `X<char>::m`, `vt<char>`, `X<int>::m`, `vt<int>`. It takes the two variables of the first body, then those of the second.
- The front end (39): `X<char>::m`, `X<int>::m`, `vt<char>`, `vt<int>`. It takes both `m` first.

Without `const` (`order_unchanged_ctl`) all three have the order of g++. So the front end's own order is not that of clang, even with nothing renamed.

## `thread_local` and function-local static variables (A7)

`X<T>::m` is `thread_local` with a dynamic initializer, and so is `a` (but in `tls_alone`).

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `tls_var_first_class` | `main` reads `X<int>::m`, `X<long>::m`, then `a`; ordinary candidate `hit(const B&,C<int>)` | differs: class `C<int>` | 30 30 30 → 39 39 39 **changed** | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54; as g++: the same | yes / no |
| `tls_var_first_class_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 30/54 | yes / no |
| `tls_var_first_step` | the same; a default argument that both images use | **Equal**; tier 2: the default argument | 30 30 30 → 39 39 39 **changed** | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 39/54; as g++: the same | yes / no |
| `tls_var_first_step_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | 54 54 54 → 54 54 54 | published, 30/54 | yes / no |
| `tls_plain_first_class` | `main` reads `a` first; class | differs: class `C<int>` | 30 30 30 → 39 39 39 **changed** | 27 27 27 → 27 27 27 | 27 27 27 → 27 27 27 | 27 27 27 → 27 27 27 | published, 39/27; as g++: the same | yes / no |
| `tls_plain_first_class_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 27 27 27 → 27 27 27 | 27 27 27 → 27 27 27 | 27 27 27 → 27 27 27 | published, 30/27 | yes / no |
| `tls_plain_first_step` | `a` first; default argument | **Equal**; tier 2: the default argument | 30 30 30 → 39 39 39 **changed** | 27 27 27 → 27 27 27 | 27 27 27 → 27 27 27 | 27 27 27 → 27 27 27 | published, 39/27; as g++: the same | yes / no |
| `tls_plain_first_step_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 27 27 27 → 27 27 27 | 27 27 27 → 27 27 27 | 27 27 27 → 27 27 27 | published, 30/27 | yes / no |
| `tls_alone` | no ordinary `thread_local`; class | differs: class `C<int>` | 30 30 30 → 27 27 27 **changed** | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | published, 27/30; as g++: the same | yes / no |
| `tls_alone_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | published, 30/30 | yes / no |
| `fnstatic` | a static variable in the body of an instantiated function; class | differs: class `C<int>` | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | published, 30/30 | yes / no |
| `fnstatic_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | published, 30/30 | yes / no |
| `fnstatic_tls` | the same, `thread_local` | differs: class `C<int>` | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | published, 30/30 | yes / no |
| `fnstatic_tls_ctl` | control: no overload in `acme` | equal | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | 30 30 30 → 30 30 30 | published, 30/30 | yes / no |

- g++ initializes all `thread_local` variables of a unit together, instantiated ones too, at the first use of any of them, in the order
  of its list. So their order moves like that of the others, also when no ordinary variable is dynamic. A
  gate that leaves them out misses these.
- clang and the front end initialize an instantiated one by itself at its first use. Nothing changes.
- A static variable in a function: nothing changes.

What is to refuse `tls_*`, by the rule as designed (not in `main` at ed4c90c1aa, not run): the start-up gate, which counts
`thread_local` variables like the others.

## A lambda in the candidate (A10)

C++20 and later. The body of the lambda names `X<T>::m`.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `lambda_ret` | `decltype([]{ return X<T>::m; }())` as the return type | differs: `X<int>::m`, raised by the lambda of `hit<int>` | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lambda_ret_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `lambda_da` | in `sizeof` in a default template argument | differs: the same | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lambda_da_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `lambda_written_ret` | a lambda with a written return type | differs: the same | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lambda_written_ret_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `lambda_type_only` | the lambda is not called | differs: the same | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lambda_type_only_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `lambda_generic` | a generic lambda | differs: the same | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lambda_generic_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `lambda_requires` | in a requires-expression | differs: the same | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lambda_requires_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `lambda_step` | in the return type of a function that both images name | **Equal**; tier 2: the declaration of `s<int>` | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lambda_step_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |
| `lambda_step_discarded` | in its parameter type | **Equal**; tier 2: the declaration of `s<int>` | - 30 30 → - 39 39 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | - 57 57 → - 54 54 **changed** | published, 39/54; as g++: the same | yes / no |
| `lambda_step_discarded_ctl` | control: no overload in `acme` | equal | - 30 30 → - 30 30 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | - 57 57 → - 57 57 | published, 30/57 | yes / no |

A lambda is a new one in each signature, so its requests are in one image only, unless the signature is formed in both.

## Two units (A14)

`u.cpp` and `m.cpp`, linked in this order. `m.cpp` has `a` and uses `X<int>::m` later. 6 is `a` first, 9 is `X<int>::m` first.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `units_begin` | the candidate is met in the initializer of a variable in `u.cpp` | differs in `u.cpp`: class `C<int>` | 6 6 6 → 9 9 9 **changed** | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9; as g++: the same | yes / no |
| `units_begin_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `units_begin_only` | the same in `decltype`: `u.cpp` has no other start-up action | differs in `u.cpp`: the same; one start-up action | 6 6 6 → 9 9 9 **changed** | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9; as g++: the same | yes / no |
| `units_begin_only_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |
| `units_both` | the same, and `u.cpp` uses `X<int>::m` in both images | differs in `u.cpp`: the same | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9 | yes / no |
| `units_both_ctl` | control: no overload in `acme` | equal | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9 | yes / no |
| `units_first_owns` | the candidate is met in `m.cpp`, and `u.cpp`, linked first, uses `X<int>::m` | differs in `m.cpp`: class `C<int>` | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9 | yes / no |
| `units_first_owns_ctl` | control: no overload in `acme` | equal | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9 | yes / no |
| `units_begin_hidden` | as `units_begin_only`, and the candidate is met inside `probe`, after a failure where the front end stops (`hidden_failure`) | **Equal**; no variable of `u.cpp` in either image, at both tiers | 6 6 6 → 9 9 9 **changed** | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 9/9 | yes / no |
| `units_begin_hidden_ctl` | control: no overload in `acme` | equal | 6 6 6 → 6 6 6 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | 9 9 9 → 9 9 9 | published, 6/9 | yes / no |

- `units_begin*`: `u.cpp` begins to define `X<int>::m`, and its copy is initialized before `a`. In `units_begin_only`
  it is the only start-up action of `u.cpp`, so a gate that wants two in one unit does not look at it; only the
  comparison of what a unit emits can see it.
- `units_both`, `units_first_owns`: right, and the logs differ.
- `units_begin_hidden`: only g++ defines `X<int>::m` in `u.cpp`. For the front end `u.cpp` defines nothing in either image.

What is to refuse them, by the rule as designed (not in `main` at ed4c90c1aa, not run):

- `units_begin`, `units_begin_only`: the one-sided rule. An instantiated variable is defined by a unit in one image only, and its
  start-up is not certainly empty. It does not ask for a second start-up action.
- `units_begin_hidden`: **known wrong**. Nothing refuses it. It is the pinned program for a stated limit: a variable that only
  a compiler instantiates, and the front end does not.

## A constexpr function defined after its use

`X<int>::m` is initialized by `f(int)`, declared `constexpr` and defined only after the use. `X<long>::m` starts with an ordinary
function that reads `X<int>::m`. Nothing else starts. The candidate in `acme` asks for `X<int>::m` first. The last digit is
`X<int>::m`, the first is what `X<long>::m` read of it: 55 is `X<int>::m` ready, 5 is `X<long>::m` too early.

| program | what differs | tier 1 log, by reading | g++ before → after | clang before → after | front end, level 22 | front end, level 19 | main (g++/clang) | namespaces |
|---|---|---|---|---|---|---|---|---|
| `late_constexpr` | the declaration is found in `acme` | differs: `X<int>::m` | 5 5 5 → 55 55 55 **changed** | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | published, 55/55; as g++: the same | yes / no |
| `late_constexpr_ctl` | control: no overload in `acme` | equal | 5 5 5 → 5 5 5 | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | published, 5/55; as g++: the same | yes / no |
| `late_constexpr_twin` | twin: `f(int)` is defined before the use | differs: the same | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | published, 55/55; as g++: the same | yes / no |
| `late_constexpr_const` | as `late_constexpr`, the member is `const` | differs: the same | 5 5 5 → 55 55 55 **changed** | 5 5 5 → 55 55 55 **changed** | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | published, 55/55; as g++: the same | yes / no |
| `late_constexpr_const_ctl` | control: no overload in `acme` | equal | 5 5 5 → 5 5 5 | 5 5 5 → 5 5 5 | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | published, 5/5; as g++: the same | yes / no |
| `late_constexpr_const_twin` | twin: `f(int)` is defined before the use | differs: the same | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | 55 55 55 → 55 55 55 | published, 55/55; as g++: the same | yes / no |

Is the start-up action real? By what each compiler emits at C++20, with `-O0`; the values are the same with `-O2`:

| program | g++ | clang | the front end's fact at the end of the unit |
|---|---|---|---|
| `late_constexpr`: `static int m` | dynamic, with a guard | constant, 5 in the object | `constant` |
| `late_constexpr_const`: `static const int m` | dynamic, with a guard | dynamic, in the list of start-up functions | `early-static` |
| the twins | constant | constant | `constant` |

- `late_constexpr`: **known gap of the start-up gate** (the front end's fact, Kiln WP-5584). The front end calls `X<int>::m` constant, so the unit
  has one start-up action and passes. A fact that follows clang does not close it: clang is constant here too, and g++ is not.
- `late_constexpr_const`: `early-static` means that the variable is not constant-initialized, and that a compiler may still
  give it its value early. Another compiler may not, and both do not. A gate that takes only `constant` as certain refuses it.

## Programs whose dropped candidate is an ordinary function

No template of its own, so nothing deduces for it.

- With no template step in the conversion either: `class_moved`, `class_moved_ref`, `class_moved_base`, and all
  `conv_*` without `conv_template_*`. Of these, wrong with at least one compiler: `class_moved`, `class_moved_ref`, `class_moved_base`, `conv_val`, `conv_cref`, `conv_rref`, `conv_fail_last`, `conv_first_val`, `conv_eptr_val`, `conv_memptr`, `conv_perfect`, `conv_perfect_first`, `conv_null`, `conv_braces`, `conv_braces_array`, `conv_op_eq`, `conv_op_eq_rev`, `conv_op_eq_rev_ne`, `conv_op_ne_eq`, `conv_op_ne_rev`, `conv_op_builtin`, `conv_op_comma`, `conv_op_andand`, `conv_op_addr`.
- With a constructor template that is tried for the conversion, all wrong: `sig_plain`, `sig_plain_late`, `ext_plain_need_fail`, `ext_perfect_plain_need`, `fold_explicit`.
- The same, unchanged: `defarg_member`, `defarg_member_late`, `ext_plain_fail_need`, `arg_*`.
