# A lambda in the signature of a member template of a class template

`member.cpp` is valid: the lambda returns `T{}`, which is `Ok` for the call. The front end reports an error when it instantiates the class `Q<int>`, before `T` is known. `plain-class.cpp` is the same with `Q` not a template.

Front end at pin 93c1f65b63, `kiln++ -fclang-compat=<level> -std=<standard> -fsyntax-only`, the same at levels 19 and 22, C++20 and C++23:

| | `member.cpp` | `plain-class.cpp` |
|---|---|---|
| front end | rejected: "no viable overloaded operator[] for type 'Ar'" | accepted |
| clang++ 19, g++ 14, g++ 16.1 | accepted, returns 7 | accepted, returns 7 |

A generic lambda called with `T{}` is accepted in the same place.
