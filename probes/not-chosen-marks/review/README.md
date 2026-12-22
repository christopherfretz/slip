# Review programs for the not-chosen-marks contract

Programs used to review the contract for marks on candidates that were not
chosen. Each case directory holds a pair: `src/` is the program before the
move (`NS` = `llvm`), `post/` after (`NS` = `mason`). `dep/dep.h` is the
read-only header (the first `namespace llvm` block), `a.cpp` the owned unit.

    python3 -I gen.py; python3 -I gen2.py; python3 -I gen3.py     # rewrites the case directories
    clang++-19 -std=c++20 -w -I<case>/src  <case>/src/a.cpp  -o src.exe  && ./src.exe;  echo $?
    clang++-19 -std=c++20 -w -I<case>/post <case>/post/a.cpp -o post.exe && ./post.exe; echo $?

Exit statuses measured with clang 19 (before / after), and what the verify
step answers for the pair (rule `relocate llvm => :: mason`), measured at two
front-end revisions with identical findings:

| case | exit | verify | finding that refuses it |
|---|---|---|---|
| `m1e`, `m1eh` | 0 / 1 | not verified | value and definition of `complete_v<Fwd>` changed |
| `m2`, `m2h` | 0 / 1 | not verified | the same |
| `m3` | 0 / 1 | not verified | the same |
| `f1` | 12 / 2 | not verified | `quote` changed; declarations of `flag(Flag<0>)` changed; bindings |
| `vconcept` | 0 / 1 | not verified | a concept's satisfaction |
| `vclass` | 0 / 1 | not verified | enumerator of `Probe<Fwd>` |
| `vsmem` | 0 / 1 | not verified | static data member value and definition |
| `vfn` | 0 / 1 | not verified | body of `probe<Fwd>()` |
| `vnoex` | 0 / 1 | not verified | exception specification of `g<Fwd>()` |
| `vdefarg` | 0 / 1 | not verified | default argument of `h<Fwd>(int)` |
| `vdmi` | 0 / 1 | not verified | default member initializer of `D<Fwd>::x` |
| `vauto` | 0 / 1 | not verified | deduced return type of `pick<Fwd>()` |
| `vlambda` | 0 / 1 | not verified | lambda in `L<Fwd>::f` |
| `vadl` | 0 / 1 | not verified | enumerator of `Pk<Fwd>` |
| `base` | 2 / 2 | not verified | operand rows of `enable_if_t` (the motivating shape) |
| `base2`, `base3` | 2 / 2 | verified | none (the loser's key is also used by live code) |

Two cases are read as well-formed on both sides (a reading, not a second
opinion): `vclass` (a class specialization has one point of instantiation and
the requires-expression is an ordinary expression) and `vadl` (the function
found by argument-dependent lookup has internal linkage).

## `f1inl`: a friend that matters with no reference to it

`f1inl/` holds the before form only. A losing candidate instantiates
`Writer<7>`, whose friend declaration makes `g` inline; the definition of `g`
in `dep/g.h` comes after the call. Move `quote` to `mason` for the after form
(replace `namespace llvm {` around `quote` and `llvm::json::quote` in `main`).

    clang++-19 -std=c++20 -w -If1inl -c f1inl/a.cpp -o a.o && nm -C a.o | grep ' g('

Measured: no symbol for `llvm::g(llvm::X)` before, a strong definition
(`T llvm::g(llvm::X)`) after. Nothing in the program refers to `g`.

`f1amb` is an attempt at an injected friend that makes a later call ambiguous
without being chosen; it showed no effect (the class is instantiated during
argument-dependent lookup on both sides).
