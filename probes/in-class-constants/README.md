# In-class constant initializers: folded, or run at start-up?

227 forms of `template <class T> struct X { static const int m = <initializer>; };`, compiled and run with g++ 13.3, g++ 14.2 and
Clang 19.1 at C++17, C++20 and C++23. Each program reads `X<int>::m` before a start-up action could have written it, so its exit
status says whether the compiler folded the initializer or runs it at start-up.

- `src/<form>.<context>.cpp`: the programs. `template`: initialized in the class, with a definition outside; `nodef`: without that
  definition; `plain`: in a class that is no template; `outside`: initialized at the definition outside the class.
- `results.tsv`: one row per compile and run. `table.tsv`: one row per form. In a cell the three letters stand for C++17, C++20 and
  C++23: F folded, R started at run time, E rejected, L not linked, U a result changed by
  undefined behaviour. Under `front_end:` (Kiln 93c1f65b6, Clang level 19) C means that Kiln records constant initialization, S that it
  records a start at run time, X that it rejects the program (`in-class initializer for static data member is not a constant
  expression`), so there is no record.
- `forms.py`, `run.py`: the forms and the runner. `run.py` writes the programs and `results.tsv`.

Condition read from the table: both compilers fold a `const` integral or enumeration member that is initialized on its in-class,
non-inline declaration when the initializer has (a) no function call (constructors, conversion functions, operators, lambdas and
builtins included), (b) no operation or operand of floating-point type, and (c) the same holds for the initializer of every `const`
variable or static member that it names. It flags all 22 forms that g++ starts while Kiln records a constant; without (c) it misses 5.
It is stricter than necessary: of 119 forms that all three compilers fold it flags 72.

The other direction (Clang starts, Kiln records a constant): no form in the class; ten builtins outside it (`__builtin_floor`, `ceil`,
`trunc`, `round`, `lround`, `sqrt`, `fmod`, `signbit`, `isgreater`, `abs`).
