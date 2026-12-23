# WP-668 probes: an in-class constant that g++ and clang do not both fold

A `const` static data member of integral or enumeration type that is
initialized in the class has to be a constant expression. g++ accepts an
initializer that it cannot evaluate, and gives the member its value at run
time. WP-631 counts such a member as a constant, so a program with one can be
published although the move changes it.

Compilers: g++ 13.3, g++ 14.2, clang 19.1, at C++17, C++20 and C++23.

- `forms.py`: the 227 forms. `run.py` writes `src/` from them, compiles and
  runs each program and writes `results.tsv`.
- `src/<form>.<context>.cpp`: `template` is a member of a class template with
  an out-of-class definition, `nodef` the same without the definition, `plain`
  a member of a class that is no template, `outside` a member of a template
  that is initialized on its out-of-class definition.
- `results.tsv`: one row for each compilation.
- `table.tsv`: one row for each form. A cell has a letter for each standard.
- `library/`: the members that the headers of libstdc++ 13 and 14 instantiate,
  each header alone. `members.cpp` is the clang plugin that lists them, for
  `sweep.py`.

`main` exits with `10*early+value`: `early` is what a variable read that was
initialized before the member's place. Folded (F): both are the same and the
program has no guard for the member. Started (R): the early read gave 0, or
there is a guard. E: does not compile. U: undefined behaviour changed the
result. The `front_end` columns are Kiln's record for the same program: C
constant, S starts, X the program was not read. They come from a build that
printed the record for each unit, not from `run.py`.

The columns `constant_but_gcc_starts` and `constant_but_clang_starts` name the
standards at which the record says constant and the compiler starts the member.

## Result

Both compilers fold an in-class initializer that the front end calls constant
when it has no function call (constructors, conversions, operators, lambdas
and builtins are calls) and no floating-point operation or operand, and the
same holds for each `const` variable that it names. All 22 forms that g++
starts fail that condition. 5 of them fail it only through a name. None of the
20 library members fails it. 72 of the 119 forms that all compilers fold fail
it too.

clang starts none of the forms in the class: it rejects the initializer. On an
out-of-class definition it starts 10, each a call of a floating-point builtin
or of `__builtin_abs`, that the front end calls constant.
