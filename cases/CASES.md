# Small cases reduced from real code

Each case is a one-unit component: `src/a.cpp` (and the headers beside it) is owned and declares in
`legacy`; `ro/` holds read-only headers. `run.sh CASE` writes a compile database and runs
`slip migrate run` from `legacy` to `acme` with Part B's options of `onboarding/first-look.md`; the
output goes to `CASE/out/`. A case with a file `policy` runs with `--policy`. `c3b` needs Boost
(`EXTRA_INC`). `STD` chooses the standard (default `c++17`).

"Earlier" is the result with kit v0.7 and g++ 13 at `-std=c++17`, with the compiler comparison.

| Case | Shape | Earlier |
|---|---|---|
| `ctl` | control: owned code using a read-only template | published |
| `c1` | a lambda called in a namespace-scope `static_assert` of a read-only header | published, accepted by the compiled comparison |
| `c2` | `this->Rep<T, D>::~Rep();` in an out-of-line member of a read-only class template | published, accepted by the compiled comparison |
| `c4` | `ref().T::~T()` | published, accepted by the compiled comparison |
| `c3` | `#ifdef M` / `#include M` / `#endif`, `M` never defined | published |
| `c3b` | owned code includes `<boost/config.hpp>` | published, decided by the records |
| `c3c` | a user-configuration inclusion through a macro, own names | published, decided by the records |
| `c3d` | `#define M <user.h>` then `#include M` | published, decided by the records |
| `c5` | a converting-constructor template restricted by `enable_if<is_convertible<...>>` | published |
| `p2` | a qualified name of a mover with a line break after `::` | published |
| `p3` | the same on one line | published |
| `p4` | unqualified `vend::Key` found through the enclosing `legacy` | published, requalified |
| `p5` | `using namespace instr::shared;` with a read-only `legacy::instr` | published, requalified |
| `p8` | the same with a read-only `legacy::proj::instr` | published, requalified |
| `p9` | qualified `instr::shared::Stamp` in the same setting | published, requalified |
| `p6` | a read-only macro `#define CHK(b) Chk b(__FILE__, __LINE__)` expanded in owned code | nothing: `unknown type name 'Chk'` |
| `p7` | `acme` already declared by read-only code; file-scope directives for both roots | published |
| `p10` | unqualified `conv<Nano, Micro>(ns)`, non-dependent argument, all three read-only in `legacy` | published, requalified |
| `p11` | the same with the template-argument list over two lines | published, requalified |
| `p12` | the same call with a dependent argument, in an out-of-line member of a class template that is instantiated | nothing: `use of undeclared identifier 'conv'` |
| `p12b` | control: `p18` with a non-dependent argument | published, requalified |
| `p18` | `p12`'s call in a class template the unit never instantiates | nothing: the image does not compile with g++ at `-std=c++17` (`'conv' was not declared in this scope`); the front end reports nothing |
| `p13` | `p2`, plus a read-only header that keeps `legacy::proj` alive | published |
| `p13c` | control: `p13` on one line | published |
| `p14` | alias `namespace blk = imp;` in an unnamed namespace; `imp` opened in two owned headers; policy `stay` of one class | published |
| `p14b` | the same, the staying class shares a nested-namespace definition with a mover | published, a split opening |
| `p14d` | `using namespace imp;` inside `legacy::proj::sub`; policy `stay` | published |
| `p14e` | a two-component alias, plus read-only text that opens `legacy::proj` | published |
| `p15` | a source file that only includes an owned header whose uncalled inline function uses `c2`'s template | nothing: `the compiler emits nothing that is written with a moved name` |
| `p15c` | control: `p15` with a `main` that calls the function | published, accepted by the compiled comparison |
| `p16` | file-scope directives for both roots; a read-only `legacy::proj::Ext` beside an owned `legacy::proj::Rec` | published |
| `p16c` | an owned header forward-declares into a wholly read-only `legacy::vend` in the same opening as a moving `proj` | published; the image has an empty `namespace acme { namespace vend { } }` |
| `p16d` | `p16c` with `using namespace acme;` in the header | published |
| `p17` | an owned macro pastes `Cfg##name` to name a read-only class; the function that expands it moves | nothing: `unknown type name 'CfgA'` |
| `p17c` | control: the class name passed whole | published |
| `s1` | a lambda stored in `std::function`; the manager emits the lambda's type name as a string | nothing: a string constant changed |
| `s2` | control: a named function object in `std::function` | published |
| `s3` | a test macro prints its argument `vend::OK` (read-only, stays); the enclosing function moves | nothing: a string constant changed, `"vend::OK" -> "::legacy::vend::OK"` |
