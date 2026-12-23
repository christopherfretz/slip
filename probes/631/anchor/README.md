# WP-631 probes: which reference places an instantiated variable

The `da_*` and `dc_*` images are written, not made by a tool: beside the relocation of `legacy`, the image moves one
declaration past another. Each instantiated variable's initializer has a side effect.

- `da_<shape>_<kind>`: a declaration that names the variable moves across the ordinary variable
  `a`. `defarg`: in a default argument; `nsdmi`: in a default member initializer; `body`: in a
  function's body; `sizeof`: unevaluated, the control. `only`: nothing else names the variable.
  Kind `N` is a static inline member of a class template, `V` a variable template.
  g++ places the variable at the declaration, whether or not the default argument or initializer
  is ever used. With `defarg_only` and `nsdmi_only` clang never initializes it at all.
- `dc_<shape>`: `vt<1>` is named first in a default argument or default member initializer that
  nothing uses, and then in `h`; `vt<2>` in `f`; the image exchanges `f` and `h`. g++ does not
  change. clang does: it orders the variables by the first reference that is USED. The front end's
  list of definitions made at the end of the unit is `vt<1>, vt<2>` on both sides. `dc_none` has
  no such declaration, and that list changes with the image.

So two places matter for one variable: its first reference counting default arguments and default
member initializers as written (g++), and its first reference counting them where they are used
(clang). `TABLE.txt`: the exit before and after, the same at C++17, C++20 and C++23; `slip verify`
at e05a4ed578 accepts every program there with no finding.

`TABLE2.txt`, the same way: `oocdef` (a member function defined out of its class moves across `a`),
`nested_sa` (a `static_assert` moves across a nested class with an inline static member),
`nested_body` (control: a member function's body is read after all members), `right_gap` (right:
the first reference moves to another function, with no variable between), `expl_move_*` (an
explicit instantiation moves across `a`), `expl_cand_*` (a candidate instantiates the variable
earlier than the explicit instantiation does), `expl_extern`, `nonconst_cross`, and `chained*` (the
candidate reaches the variable through a function it evaluates). Images of `oocdef`, `nested_*` and
`expl_move_*` are written; the others only move `legacy` to `acme`.
