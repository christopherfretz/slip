# An `extern "C" constexpr` function split by an ordinary-mode move

A read-only header declares a C-linkage function, an owned header defines it
`constexpr`, and a template that stays behind calls it. The run moves the
definition to the new namespace; the declaration cannot move. The image is
published by the ordinary mode with the verdict `verified` and no finding.

Both namespaces now declare the same C-linkage function. The likely cause of
the difference (read from the values, not traced): clang++ takes the definition
for both, and g++ keeps them apart in constant evaluation: the
declaration found from `legacy` has no `constexpr` definition, the default
template argument is not a constant, and overload resolution takes the other
`pick`.

| value (exit code) | clang++ 19 | g++ 14 |
|---|---|---|
| `before/` | 25 | 25 |
| `after/`, published by the ordinary mode | 25 | **35** |
| the image site ladders publish | 25 | 25 |

The same at C++17, C++20 and C++23. Measured at 48cf25e600.

Run (`cdb.json` lists `before/m.cpp` and `before/b.cpp` with `clang++-19 -std=c++20`):

    sh run.sh                     # both images, both compilers, three standards
    slip migrate run --closed-world --db cdb.json --from legacy --to acme \
      --owned before/m.cpp --owned before/b.cpp --owned before/own.h \
      --owned before/def.h --readonly before/dep --store st --patch out.patch

`published.patch` is the edit of that run at C++20.
