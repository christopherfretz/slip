# Compatibility level 19 rejects a defaulted comparison that clang 19 accepts

`min.cpp` is valid: the defaulted `operator!=` finds `n::operator==` through the using-directive. `ne.cpp`, `ne-global.cpp` and `lt.cpp` are longer forms.

Front end at pin 93c1f65b63, `kiln++ -fclang-compat=<level> -std=<standard> -fsyntax-only min.cpp`, the same at C++20 and C++23:

| | `min.cpp` |
|---|---|
| level 19 | rejected: "object of type 'L' cannot be compared because its 'operator!=' is implicitly deleted" |
| level 22 (the default) | accepted |
| clang++ 19.1.7 | accepted |
| g++ 14 | accepted |

Control: without `using namespace n;` both levels reject the program, as they should.

At level 19 the three longer forms are rejected too, and accepted at level 22.

Slip chooses level 19 when the compile command names `clang++-19`, so there such a file does not parse.
