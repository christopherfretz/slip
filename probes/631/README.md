# WP-631 probes: an implicit instantiation with a side effect

Every program here returns another value after the move of `legacy` to `acme`, on at
least one compiler: 50 for 7, and 7 for 50 in the two `*_complete`. In each, name lookup after the move also meets a function
of `acme` (in `dep/d.h`, read-only, the same on both sides). That function is
rejected, but trying it instantiates something: a class whose friend definition
becomes visible, a class while its argument is incomplete, or a static data member
whose initializer has a side effect. The selected functions and the answers of the
checks stay the same.

- `call_init` is the reduced program: standard C++ only, no concept, wrong on both
  compilers. `sat_init` is the same through a satisfied `requires` check, `ctor_init`
  through an operator call. `call_plain_bcp` and `sat_bcp` use `__builtin_constant_p`.
- `plain_*` (16): the rejected function is no template (`hit(const Inj<int>&)`), met by
  an unsatisfied check. The check has no record of the attempted conversion.
- `template_*` (34): the rejected function is a template, met by an unsatisfied check.
  The check records the deduction, and that record or a definite row refuses the image.
- `*_adl_*`: the concept is the library's and the type moves. `*_own_*`: the concept
  moves too.

The two `plain_*_conv_ref` are the same programs as the two `plain_*_conv_bcp`, so these
are 53 distinct programs, 14 of them `plain_*`. `checks/` has the programs with a
satisfied check, with their own table.

`TABLE.txt` gives every program with its exit before and after, per compiler
(clang++-19, g++-14, no `-O` flag) and standard (C++20, C++23). `verify main` is
`slip verify` with the rule `relocate legacy => :: acme`; the answer is the same at both
standards. `with row change` is the same with an unlanded change that takes an
unresolved name in an unsatisfied check for an ordinary row. Marks: `both-compilers` is
wrong on both compilers at both standards; `builtin_constant_p` uses that builtin;
`main-publishes`: an ordinary `slip migrate run` publishes the wrong image at both
standards (measured for the programs without `template_` only). `verify main` and
`main-publishes` were measured at e05a4ed578, `with row change` at 6c3664d096 (WP-620)
plus that change, so these two columns differ by WP-620 as well.

Build one: `clang++-19 -std=c++20 -w -Idep pre/m.cpp && ./a.out; echo $?`, then `post/m.cpp`.
