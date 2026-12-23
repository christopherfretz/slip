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

`TABLE3.txt`: a variable that is constant-initialized and has no destructor, first named in a
default argument or default member initializer. Its own place cannot be observed; what its
initializer instantiates can.

- `iu_<kind>_<form>_<shape>`: the initializer completes `Inj<1>`, which defines the friend `flag`
  that `Tag` declares, and the image moves the naming across a declaration that asks whether `flag`
  is a constant expression. Kind `plain` is an `int`, `const` a `const int`; form `V` a variable
  template, `N` an inline static member, `O` a static member defined out of its class. `lam`,
  `local`, `nested`, `arg`: other places of the default argument or initializer; `call`, `member`,
  `base`, `size`: other ways to complete the class. `iu_late_*`: the reader is a constant or
  dynamic initializer. g++ instantiates the initializer where the variable is named, clang the
  `int` one only for a use. Every wrong program has the friend as an entry in both images. So has
  the right one `iu_right_gap`; `iu_right_hidden` has none.
- `cc_<kind>_<shape>`: the initializer instantiates a SECOND variable, `N<1>::m`, which is
  initialized dynamically: `vt` holds its address, `wt` gets it from a constexpr function, `ct` is
  a const pointer, `zt` a lambda that reads it. `defarg` and `nsdmi`: `vt<1>` is named first in a
  default argument that nothing uses and then in `h`; the image exchanges `h` and `f`, which names
  `N<2>::m`. Wrong on clang only, with no friend. `none` has no default argument, `cross` moves it
  across the variable `a`. So a mark "first needed in a default argument" on `vt<1>` alone is not
  enough: once `vt<1>` is left out as constant, only the same mark on `N<1>::m` shows the program.

The same exits at C++17, C++20 and C++23; "E1 entry": a friend defined by an instantiated class and
declared elsewhere, in both images. "slip verify": at main (ed4c90c1aa).
- `sw_<form>_<shape>`: the first need of `N<1>::m` is in a default argument (`N`), a default member
  initializer (`S`) or a default argument that names `vt<1>`, which holds the address (`C`) in one
  image, and in the ordinary function `h` in the other: the image exchanges the two. `wrong` has
  `f`, which names `N<2>::m`, between them, and differs on clang only. `right` has not, and `after`
  has the default argument behind `h` in both images. The mark "first needed in a default argument"
  is on one image of `wrong` and of `right`: both are refused, and `right` is a right program lost.
