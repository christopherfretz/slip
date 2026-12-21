# Defining a function across a using-declaration

Run clang++-19 -std=c++20 -fsyntax-only on before/m.cpp and after/m.cpp.
The second must diagnose gen.inc line 3 because the using-declaration in
old::sub does not make f definable there. GCC 14 also rejects the definition.
The second reader b.cpp only reads the header.

The input for migration is before/ with both translation units owned,
gen.inc rebuilt, old to acme, stay old::split::spare, site ladders and
10 judge rounds. The experiment added a second directive, withdrew it
on ambiguity at split::spare and tried four imports. The judge accepted
after/ at the fourth comparison. Trailing spaces have been stripped.
