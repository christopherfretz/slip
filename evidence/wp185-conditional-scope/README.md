# Conditional chains can change the enclosing C++ scope

Slip #245 round 1, Kiln `9ab0b8f27`. A conditional branch opens a
namespace and an independent conditional closes it. Both configurations
of `pre.cpp` compile. A wrap over the first preprocessor chain, keeping
its bodies and resuming the destination at the next declaration, changes
the namespace of `other` in the `ALT` configuration. `predicted-post.cpp`
is the direct demonstration of that wrap.

```sh
clang++-19 -std=c++20 -fsyntax-only pre.cpp
clang++-19 -std=c++20 -DALT -fsyntax-only pre.cpp
clang++-19 -std=c++20 -fsyntax-only predicted-post.cpp
clang++-19 -std=c++20 -DALT -fsyntax-only predicted-post.cpp
```

The first three commands succeed. The final command fails on
`legacy::shifted::other`.

`trace.rs` uses the typed Kiln APIs through `slip_kiln`. Build it against
this revision's `slip_kiln` library and run it in this directory.
`trace.log` has the exact result. Kiln records branch 1 at 97–102 as
`NotTaken` without `ALT`, and its body range 102–156. Its matching
`#endif` is at 156–162 in both readings. At offset 163, just after the
chain, `placement_admissible` sees `legacy` in the default configuration
and `shifted` with `-DALT`. The skipped arm's C++ scope effect cannot be
read from the default observer's placement answer. Slip's guard refuses
that wrap until the relevant geometry can be certified.
