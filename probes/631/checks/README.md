# WP-631 probes: the same effect inside a satisfied check

Every check here is satisfied before and after the move of `legacy` to `acme`, with the
same answer. Trying a function of `acme` inside it instantiates something, as in the
programs one directory up. A name is `<kind of check>_<use>_<candidate>`.

Kinds of check, by what holds the `requires`-clause:
- `auto`: an abbreviated function template `int h(auto t)`; `member`: the same as a member
  of a class template; `eq`: the implicit `operator==` of a constrained defaulted `<=>`.
- `guide`: a deduction guide.
- `lambda`: a lambda in a function template that returns `int`; `lambda_deduced`: in one that
  returns `auto`, so the body is instantiated at the call; `lambda_variable`: in a static data member.

Uses: `call` (`requires { hit(x); }`), `size` (`sizeof(hit(x)) == sizeof(int)`), `value`
(`hit(x) == 1`), `noexc` (`noexcept(hit(x)) || true`), `nested` (a nested requirement).

Candidates in `acme`: `ctl` (a plain template, no effect); `inj_conv` (no template: takes
`const Inj<int>&`); `inj_body`, `inj_auto`, `inj_ret` (a template that instantiates `Inj` in its
body, in a deduced return type, in a default argument); `reg_auto` (a deduced return type
that instantiates a static data member whose initializer has a side effect). The
kinds `auto`, `member`, `eq` and `guide` are here with `inj_conv` only, the lambdas with all.

`TABLE.txt`: the exit before and after, per compiler (clang++-19, g++-14, no `-O` flag) and
standard, measured again from these files. `verify main` is `slip verify` at e05a4ed578 with the
rule `relocate legacy => :: acme`: `accepted`, `definite row`, or the causes of the indeterminate
rows that alone refuse it. `account waived` is an experiment build of an older main that
waives a missing account of a satisfaction; it never landed. Both answers are the
same at both standards. Marks: `both-compilers`, wrong on both at both standards; `main-publishes`,
an ordinary `slip migrate run` at e05a4ed578 publishes the wrong image at both standards
(run for the `guide` programs only).
