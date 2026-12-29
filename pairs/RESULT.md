# Before / after pairs of the reduced cases, for the outcome digest

32 pairs at `-std=c++17` (this directory) and 33 at `-std=c++23` (`pairs-cxx23/`), made from the cases of `cases/`.
Digest verdicts at C++17: **0 equal, 0 equal in core, 27 unknown, 4 different, 1 without a verdict** (the front end
panics); 6 cases have no pair. The 4 `different` say nothing about the digest: the harness's words cannot express
their maps, so they ran without one.

`unit equal` in an `expect` file is what Slip's own judge found, not a proven truth. No `expect` was edited to fit a
verdict.

## Three things to look at first

1. **The digest panics on `sizeof` of an expression**, and one panic ends the harness's run over all pairs. `s2`
   (`<functional>`) meets it. This is enough, as `before.cpp` with any map:

   ```cpp
   namespace legacy { int f(int a) { return sizeof a; } }
   ```

   `UnaryExprOrTypeTraitExpr has no single operand` (`crates/kiln_ast/src/expr.rs:3723`), called from `unary_trait` in
   the digest's expression walk (`kiln_sema::outcome::expr`). `sizeof(int)`, `alignof(int)`, and `sizeof(T)` and
   `alignof(T)` of a template parameter do not panic.
2. **`p18` at C++23 is a pair Slip accepted whose image has lost a lookup.** In the image, `Waiter<T>::f` in
   `acme::proj` still calls `conv<::legacy::Nano, ::legacy::Micro>(ns)` unqualified, and `conv` stayed in `legacy`. The
   unit never instantiates `Waiter`, and both sides compile. With one more line that calls `Waiter<long>().f()`, the
   source compiles and the image does not (g++ 13.3.0 and clang 19: `conv` not declared). At C++17 g++ refuses the
   image, and Slip publishes nothing. The digest prints two `unknown` rows for this pair (`legacy::Micro`,
   `legacy::Nano`) and nothing for `Waiter` or `Waiter<T>::f`; it prints no equal rows, so whether they have a row at
   all is not visible.
3. **`rename` does not fit a destination that already exists** (`c2`, `p15`, `p15c`): see "The rename map".

## What was run

- Slip: `proof/run7` at `15638760fa85` (front end `10fb7ab215fa`), `cases/run.sh` with the compiled comparison on.
- Compiler: g++ 13.3.0, x86_64, both as the build's compiler and for the comparison.
- Digest: the front end's `integration/digest` at `da1dbf2bcb9d`, `outcome_pairs`, each pair alone. That harness reads
  the newest libstdc++ of the machine, here release 14, while Slip's run read release 13. Only `c5` and `s2` include a
  standard header.

## Per case, `-std=c++17`

"Left in `legacy`" is what the published image still has there. Rows are the harness's lines, the first three.

| Case | Slip accepted by | Left in `legacy` | Digest, unit | Rows not equal | First three |
|---|---|---|---|---|---|
| `c1` | compiled comparison | `legacy::vend` (read-only) | unknown | 9 | `unknown NotCovered(class) legacy::W`<br>`unknown NotCovered(InitListExpr) legacy::use(legacy::W)`<br>`unknown Unkeyable(UnnumberedLambda) legacy::vend::(lambda at ro/lib.h:4:16)` |
| `c2` | compiled comparison | nothing | unknown: `MapRejected(RenameCollision)` | 0 | no rows; see "The rename map" |
| `c3` | records | nothing | unknown | 4 | `unknown NotCovered(class) legacy::W`<br>`unknown NotCovered(InitListExpr) legacy::use(legacy::W)`<br>`unknown NotCovered(InitListExpr) main()` |
| `c3c` | records | nothing | unknown | 4 | `unknown NotCovered(class) legacy::W`<br>`unknown NotCovered(InitListExpr) legacy::use(legacy::W)`<br>`unknown NotCovered(InitListExpr) main()` |
| `c3d` | records | nothing | unknown | 4 | `unknown NotCovered(class) legacy::W`<br>`unknown NotCovered(InitListExpr) legacy::use(legacy::W)`<br>`unknown NotCovered(InitListExpr) main()` |
| `c4` | compiled comparison | nothing | unknown | 4 | `unknown NotCovered(class) legacy::W`<br>`unknown NotCovered(declared) legacy::W::~W()`<br>`unknown NotCovered(InitListExpr) main()` |
| `c5` | records | nothing | unknown | 5 | `unknown NotCovered(class) legacy::W`<br>`unknown NotCovered(CXXDefaultArgExpr) legacy::use(legacy::W)`<br>`unknown NotCovered(InitListExpr) main()` |
| `ctl` | records | nothing | unknown | 4 | `unknown NotCovered(class) legacy::W`<br>`unknown NotCovered(InitListExpr) legacy::use(legacy::W)`<br>`unknown NotCovered(InitListExpr) main()` |
| `p10` | records | `legacy::{Nano,Micro,conv}` (read-only) | unknown | 5 | `unknown NotCovered(class) legacy::Micro`<br>`unknown NotCovered(class) legacy::Nano`<br>`unknown NotCovered(class) legacy::proj::Waiter<int>` |
| `p11` | records | `legacy::{Nano,Micro,conv}` (read-only) | unknown | 5 | `unknown NotCovered(class) legacy::Micro`<br>`unknown NotCovered(class) legacy::Nano`<br>`unknown NotCovered(class) legacy::proj::Waiter<int>` |
| `p12b` | records | `legacy::{Nano,Micro,conv}` (read-only) | unknown | 2 | `unknown NotCovered(class) legacy::Micro`<br>`unknown NotCovered(class) legacy::Nano` |
| `p13` | records | `legacy::proj::Ext` (read-only) | unknown | 4 | `unknown NotCovered(class) legacy::proj::Ext`<br>`unknown NotCovered(class) legacy::proj::It`<br>`unknown NotCovered(class) legacy::proj::Rec` |
| `p13c` | records | `legacy::proj::Ext` (read-only) | unknown | 4 | `unknown NotCovered(class) legacy::proj::Ext`<br>`unknown NotCovered(class) legacy::proj::It`<br>`unknown NotCovered(class) legacy::proj::Rec` |
| `p14` | records | policy: `legacy::proj::imp::R` | different (3) | 8 | `unknown Unkeyable(UnnamedNamespace) acme::proj::(anonymous namespace)::f()`<br>`added acme::proj::g()`<br>`added acme::proj::imp::A` |
| `p14b` | records | policy: `legacy::proj::imp::R` | different (3) | 10 | `unknown Unkeyable(UnnamedNamespace) acme::proj::(anonymous namespace)::f()`<br>`added acme::proj::g()`<br>`added acme::proj::imp::A` |
| `p14d` | records | policy: `legacy::proj::sub::imp::R` | different (3) | 8 | `added acme::proj::sub::f()`<br>`added acme::proj::sub::imp::A`<br>`added acme::proj::sub::imp::B` |
| `p14e` | records | policy: `legacy::proj::sub::imp::R`; `legacy::proj::Ext` (read-only) | different (3) | 11 | `unknown Unkeyable(UnnamedNamespace) acme::proj::(anonymous namespace)::f()`<br>`added acme::proj::g()`<br>`added acme::proj::sub::imp::A` |
| `p15` | compiled comparison | nothing | unknown: `MapRejected(RenameCollision)` | 0 | no rows; see "The rename map" |
| `p15c` | compiled comparison | nothing | unknown: `MapRejected(RenameCollision)` | 0 | no rows; see "The rename map" |
| `p16` | records | `legacy::proj::Ext` (read-only) | unknown | 4 | `unknown NotCovered(class) acme::Alloc`<br>`unknown NotCovered(InitListExpr) f()`<br>`unknown NotCovered(class) legacy::proj::Ext` |
| `p16c` | records | `legacy::vend::Date` (read-only) | unknown | 4 | `unknown NotCovered(class) acme::Alloc`<br>`unknown NotCovered(InitListExpr) f()`<br>`unknown NotCovered(class) legacy::proj::Rec` |
| `p16d` | records | `legacy::vend::Date` (read-only) | unknown | 4 | `unknown NotCovered(class) acme::Alloc`<br>`unknown NotCovered(InitListExpr) f()`<br>`unknown NotCovered(class) legacy::proj::Rec` |
| `p17c` | records | `legacy::cfg::{Base,CfgA}` (read-only) | unknown | 3 | `unknown NotCovered(class) legacy::cfg::Base`<br>`unknown NotCovered(class) legacy::cfg::CfgA`<br>`unknown NotCovered(StringLiteral) legacy::cfg::regAll()` |
| `p2` | records | `legacy::vend::Key` (read-only) | unknown | 4 | `unknown NotCovered(class) legacy::proj::It`<br>`unknown NotCovered(class) legacy::proj::Rec`<br>`unknown NotCovered(class) legacy::vend::Key` |
| `p3` | records | `legacy::vend::Key` (read-only) | unknown | 4 | `unknown NotCovered(class) legacy::proj::It`<br>`unknown NotCovered(class) legacy::proj::Rec`<br>`unknown NotCovered(class) legacy::vend::Key` |
| `p4` | records | `legacy::vend::Key` (read-only) | unknown | 2 | `unknown NotCovered(InitListExpr) legacy::proj::use()`<br>`unknown NotCovered(class) legacy::vend::Key` |
| `p5` | records | `legacy::instr` (read-only) | unknown | 2 | `unknown NotCovered(class) legacy::instr::shared::Stamp`<br>`unknown NotCovered(InitListExpr) legacy::proj::use()` |
| `p7` | records | `legacy::vend::Key` (read-only) | unknown | 5 | `unknown NotCovered(class) acme::Alloc`<br>`unknown NotCovered(InitListExpr) f()`<br>`unknown NotCovered(class) legacy::proj::Held` |
| `p8` | records | `legacy::proj::instr` (read-only) | unknown | 2 | `unknown NotCovered(class) legacy::proj::instr::shared::Stamp`<br>`unknown NotCovered(InitListExpr) legacy::proj::use()` |
| `p9` | records | `legacy::proj::instr` (read-only) | unknown | 2 | `unknown NotCovered(class) legacy::proj::instr::shared::Stamp`<br>`unknown NotCovered(InitListExpr) legacy::proj::use()` |
| `s2` | records (1), one row undecided | nothing | none: panic | - | `UnaryExprOrTypeTraitExpr has no single operand` |
| `s3` | records (1), one changed text accepted (2) | `legacy::vend::Status` (read-only) | unknown | 3 | `unknown NotCovered(StringLiteral) legacy::proj::run()`<br>`unknown NotCovered(enumeration) legacy::vend::Status`<br>`unknown NotCovered(ConditionalOperator) report(const char *, bool)` |

1. "Records" is the word of the log's summary line (`decided by the records`). The compiled comparison ran on every
   published case, those included, and found equal code in each. For `s2` the same line adds `1 of them although a row
   stayed undecided`.
2. `s3`: the image changes a string constant, `"vend::OK"` to `"::legacy::vend::OK"` (a macro prints its argument). The
   tool accepts that by a rule for printed macro arguments and lists it; `cases/CASES.md` records an older tool that
   published nothing.
3. No map: see "Pairs with the verdict `different`".

The `every_unit_equals_itself_and_two_runs_agree` test passes for every pair but `s2` (the panic).

### The rename map

`c2`, `p15` and `p15c` move everything, so they have `rename legacy -> acme`. Read-only code already declares
`acme::vend`, and the digest answers `MapRejected(RenameCollision)` with no rows. The harness's second order cannot work
either: its inverse, `acme -> legacy`, also renames `acme::vend`, which did not move, and the unit comes out
`Different`. With `move legacy -> acme: W, use` in place of the `rename` line (tried in a scratch copy, not in the
pairs), both orders agree and the unit is `unknown`:

| Case | Rows with the `move` line |
|---|---|
| `c2`, `p15c` | `NotCovered(class)` for `acme::vend::Rep<legacy::W, int>` and `legacy::W`; `NotCovered(InitListExpr)` for `main()` |
| `p15` | `NotCovered(class)` for `acme::vend::Rep<legacy::W, int>` and `legacy::W` |

## `Unknown` reasons, `-std=c++17`

Rows the harness prints, over the 28 pairs that have rows (all but `c2`, `p15`, `p15c`, `s2`).

| Reason | Rows | Pairs |
|---|---|---|
| `NotCovered(class)` | 60 | 27 |
| `NotCovered(InitListExpr)` | 24 | 19 |
| `Unkeyable(UnnamedNamespace)` | 6 | 3 |
| `Unkeyable(UnnumberedLambda)` | 4 | 1 |
| `NotCovered(CXXDefaultInitExpr)` | 2 | 2 |
| `NotCovered(StringLiteral)` | 2 | 2 |
| `NotCovered(member-initializer)` | 2 | 2 |
| `NotCovered(CXXDefaultArgExpr)` | 1 | 1 |
| `NotCovered(ConditionalOperator)` | 1 | 1 |
| `NotCovered(declared)` | 1 | 1 |
| `NotCovered(enumeration)` | 1 | 1 |
| total | 104 | |

- Not in the table: the unit-level `MapRejected(RenameCollision)` of three pairs.
- The harness does not print an `unknown` row of an entity written in a system header, so such rows of `c5` are not
  counted. `s2` gives no rows.
- The four pairs without a map are counted. Their `Unkeyable(UnnamedNamespace)` rows appear once per side.
- The predeclared `std::__va_list` row of aarch64 does not occur: this ran on x86_64.

## Pairs with the verdict `different`

All four are the cases with a policy `stay` of one class. Their `expect` has `# map not expressible`, so the harness
compared them under the identity, where every moved entity must come out as removed and added and its user as
different. They need a map that moves members of two namespaces while a plain class beside them stays. The harness
has one `move` line, for direct members of one namespace, and `stay` only for specializations.
`DeclIdentityMove` itself takes a list of declarations from anywhere below the `from` namespace, so the `expect`
syntax looks like the only obstacle; this was read in the code, not tried.

### `p14`

```text
added acme::proj::g()
added acme::proj::imp::A
removed legacy::proj::g()
removed legacy::proj::imp::A
different main()
```

Before, `src/a.cpp` around `f` and `main`, then `src/h1.h` and `src/h2.h` around the classes:

```cpp
namespace legacy::proj {
namespace {
namespace blk = imp;
int f() { blk::R r{1}; blk::A a{2}; return r.r + a.a; }
}
int g() { return f(); }
}
int main() { return legacy::proj::g() - 3; }
// h1.h
namespace legacy { namespace proj { namespace imp {
struct A { int a; };
} } }
// h2.h
namespace legacy::proj::imp {
struct R { int r; };
}
```

After, `src/a.cpp` around `f` and `main`, then `src/h1.h` and `src/h2.h` around the classes:

```cpp
namespace acme::proj {
namespace {
namespace blk = imp;
int f() { ::legacy::proj::imp::R r{1}; blk::A a{2}; return r.r + a.a; }
}
int g() { return f(); }
}
int main() { return acme::proj::g() - 3; }
// h1.h
namespace acme { namespace proj { namespace imp {
struct A { int a; };
} } }
// h2.h
namespace legacy::proj::imp {
struct R { int r; };
}
```


### `p14b`

```text
added acme::proj::g()
added acme::proj::imp::A
added acme::proj::imp::B
removed legacy::proj::g()
removed legacy::proj::imp::A
removed legacy::proj::imp::B
different main()
```

Before, `src/a.cpp` around `f` and `main`, then `src/h1.h` and `src/h2.h` around the classes:

```cpp
namespace legacy::proj {
namespace {
namespace blk = imp;
int f() { blk::R r{1}; blk::A a{2}; blk::B b{3}; return r.r + a.a + b.b; }
}
int g() { return f(); }
}
int main() { return legacy::proj::g() - 6; }
// h1.h
namespace legacy { namespace proj { namespace imp {
struct A { int a; };
} } }
// h2.h
namespace legacy::proj::imp {
struct R { int r; };
struct B { int b; };
}
```

After, `src/a.cpp` around `f` and `main`, then `src/h1.h` and `src/h2.h` around the classes:

```cpp
namespace acme::proj {
namespace {
namespace blk = imp;
int f() { ::legacy::proj::imp::R r{1}; blk::A a{2}; blk::B b{3}; return r.r + a.a + b.b; }
}
int g() { return f(); }
}
int main() { return acme::proj::g() - 6; }
// h1.h
namespace acme { namespace proj { namespace imp {
struct A { int a; };
} } }
// h2.h
namespace acme::proj::imp {
} namespace legacy::proj::imp { struct R { int r; }; } namespace acme::proj::imp {
struct B { int b; };
}
```


### `p14d`

```text
added acme::proj::sub::f()
added acme::proj::sub::imp::A
added acme::proj::sub::imp::B
removed legacy::proj::sub::f()
removed legacy::proj::sub::imp::A
removed legacy::proj::sub::imp::B
different main()
```

Before, `src/a.cpp` around `f` and `main`, then `src/h1.h` and `src/h2.h` around the classes:

```cpp
namespace legacy::proj::sub {
using namespace imp;
int f() { R r{1}; A a{2}; B b{3}; return r.r + a.a + b.b; }
}
int main() { return legacy::proj::sub::f() - 6; }
// h1.h
namespace legacy { namespace proj { namespace sub { namespace imp {
struct A { int a; };
} } } }
// h2.h
namespace legacy::proj::sub::imp {
struct R { int r; };
struct B { int b; };
}
```

After, `src/a.cpp` around `f` and `main`, then `src/h1.h` and `src/h2.h` around the classes:

```cpp
namespace acme::proj::sub {
using namespace ::legacy::proj::sub::imp; using namespace ::acme::proj::sub::imp;
int f() { ::legacy::proj::sub::imp::R r{1}; A a{2}; B b{3}; return r.r + a.a + b.b; }
}
int main() { return acme::proj::sub::f() - 6; }
// h1.h
namespace acme { namespace proj { namespace sub { namespace imp {
struct A { int a; };
} } } }
// h2.h
namespace acme::proj::sub::imp {
} namespace legacy::proj::sub::imp { struct R { int r; }; } namespace acme::proj::sub::imp {
struct B { int b; };
}
```


### `p14e`

```text
added acme::proj::g()
added acme::proj::sub::imp::A
added acme::proj::sub::imp::B
removed legacy::proj::g()
removed legacy::proj::sub::imp::A
removed legacy::proj::sub::imp::B
different main()
```

Before, `src/a.cpp` around `f` and `main`, then `src/h1.h` and `src/h2.h` around the classes:

```cpp
namespace legacy::proj {
namespace {
namespace blk = sub::imp;
int f() { blk::R r{1}; blk::A a{2}; blk::B b{3}; return r.r + a.a + b.b; }
}
int g() { return f(); }
}
int main() { return legacy::proj::g() - 6; }
// h1.h
namespace legacy { namespace proj { namespace sub { namespace imp {
struct A { int a; };
} } } }
// h2.h
namespace legacy::proj::sub::imp {
struct R { int r; };
struct B { int b; };
}
```

After, `src/a.cpp` around `f` and `main`, then `src/h1.h` and `src/h2.h` around the classes:

```cpp
namespace acme::proj {
namespace {
namespace blk = sub::imp;
int f() { ::legacy::proj::sub::imp::R r{1}; blk::A a{2}; blk::B b{3}; return r.r + a.a + b.b; }
}
int g() { return f(); }
}
int main() { return acme::proj::g() - 6; }
// h1.h
namespace acme { namespace proj { namespace sub { namespace imp {
struct A { int a; };
} } } }
// h2.h
namespace acme::proj::sub::imp {
} namespace legacy::proj::sub::imp { struct R { int r; }; } namespace acme::proj::sub::imp {
struct B { int b; };
}
```

## Cases without a pair

| Case | Reason |
|---|---|
| `c3b` | not run: needs Boost, which the machine does not have |
| `p6` | nothing published: `unknown type name 'Chk'` |
| `p12` | nothing published: `use of undeclared identifier 'conv'` |
| `p17` | nothing published: `unknown type name 'CfgA'` |
| `p18` | C++17 only. Nothing published: the image does not compile, `'conv' was not declared in this scope` |
| `s1` | nothing published: a string constant changed, `"*ZN6legacy3runEiEUliE_"` to `"*ZN4acme3runEiEUliE_"` |

## `-std=c++23`

Done, in `pairs-cxx23/`. The same 32 cases publish, and `p18` in addition: 33 pairs, 0 equal, 28 unknown, 4 different,
1 panic. For the 32 the images, unit verdicts and printed rows are those of C++17. `s2` is there accepted by the compiled
comparison, not by the records. `p18` adds two `NotCovered(class)` rows.

## How the maps were chosen

- `rename legacy -> acme` where the image has nothing left in `legacy`.
- The `move` form where anything is left there, **also where that is only read-only code** and every owned entity
  moved (18 pairs at C++17). `rename` would claim that the read-only entities moved too.
- `move legacy -> acme: proj` names a namespace: `DeclIdentityMove` then moves all of it.

## Layout

- The harness reads `tests/outcome/` at the root of the front end, not under `crates/kiln_driver/`.
- `args` with `-Iro` and `main` with `src/a.cpp` work as they are; relative paths are those of each side.
- Empty `ro/` directories hold a `.keep` file, as in `cases/`.

## Run the pairs again

Against a newer front end, in a scratch checkout of it (`FE`), from the root of this branch:

```sh
git -C "$FE" fetch origin && git -C "$FE" checkout --detach <revision>
pairs-tools/one-by-one.sh "$FE" pairs result-17
pairs-tools/one-by-one.sh "$FE" pairs-cxx23 result-23
grep -H '^unit' result-17/*.txt            # units that are not equal
grep -L '^unit' result-17/*.txt            # equal units, and panics:
grep -l 'panicked at crates/kiln_ast' result-17/*.txt
grep -ho '^unknown [A-Za-z]*([^)]*)' result-17/*.txt | sort | uniq -c | sort -rn
```

Once no pair panics, all at once: `cp -r pairs/*/ "$FE/tests/outcome/"`, then in `FE`
`cargo test -p kiln_driver --test outcome_pairs`. That run was made here too, and stopped at the panic of `s2`.

To make the pairs again: copy `cases/` to `RUN/cases`, run `run.sh` there for each case with `SLIP`, `STD`,
`CXX=/usr/bin/g++-13`, `COMPARE_WITH=/usr/bin/g++-13` and `GXX_WRAPPER` (the tool's `onboarding/gxx-wrapper.sh`), then
`python3 pairs-tools/mkpairs.py RUN NEW_DIRECTORY c++17`.
