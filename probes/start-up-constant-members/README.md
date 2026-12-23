# Constant static members that are not declared constant

Two forms of a static data member of a class template. Each is defined out of
its class with a constant initializer, and is neither `const`, `constexpr` nor
`constinit`.

| File | Form | Found in |
|---|---|---|
| `static-member-literal.cpp` | `= false` | googletest, `TypeIdHelper<T>::dummy_` |
| `static-member-function-addresses.cpp` | a class of function addresses | LLVM, `UniqueFunctionBase<...>::CallbacksHolder<...>::Callbacks` |
| `control-call.cpp` | `= f()`, the control | |

Does the object file run code at start-up for the variable? Read from the
assembly: `-S`, then a search for `_GLOBAL__sub_I`, `__cxx_global_var_init`,
`init_array` and `_ZGV`.

| File | clang++ 19 | g++ 13 | g++ 14 |
|---|---|---|---|
| `static-member-literal.cpp` | no | no | no |
| `static-member-function-addresses.cpp` | no | no | no |
| `control-call.cpp` | yes | yes | yes |

Each answer is the same at `-O0` and `-O3`, in C++17, C++20 and C++23.

The question to the front end: a fact on the variable that says that no compiler
runs its initializer at start-up. "The initializer is a constant expression"
does not say it.
