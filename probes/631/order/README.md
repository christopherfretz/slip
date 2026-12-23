# WP-631 probes: the order of dynamic initialization

A candidate in `acme` is dropped by overload resolution, but only after its check read the
static data member `X<...>::m`. That instantiates the member's definition, whose initializer
has a side effect, earlier than before the move of `legacy` to `acme`. No other fact of
the program changes, so nothing else can refuse these.

- `swap`, `swap_dep`: two instantiated variables change places. Both compilers change.
- `cross`, `cross_dep`: the first reference moves across an ordinary variable. g++ orders an
  instantiated variable by the position of its first reference, so only it changes.
- `sa_cross`: the same, with the reference in the second of two consecutive `static_assert`s.
- `grain`: both references are in ONE ordinary class, in the initializers of two of its inline
  static data members. An anchor that names only the namespace member does not see it.
- `ctl`: the candidate reads no variable. Nothing changes.

`TABLE.txt`: the exit before and after with clang++-19 and g++-14 (no `-O` flag), the same at
C++17, C++20 and C++23. `verify main` is `slip verify` at e05a4ed578 at the three standards.
`migrate run` is an ordinary run, a `--site-ladders` run and a run of the engine
(`--judged-control`), each at the three standards: all nine publish the move, and the published
files were built and run with both compilers. `wrong` names the compilers whose exit changed.
