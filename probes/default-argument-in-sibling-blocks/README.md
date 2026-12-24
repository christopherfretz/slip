# Default arguments of a function declared in several blocks

A function may be declared in several blocks of one function body. Declarations
in different scopes have distinct sets of default arguments: one in an inner
block, or in a block next to it, does not acquire a default from another
([dcl.fct.default]/4).

The front end gives a block-scope declaration the default arguments of the
previous declaration in any block of the same function.

- `overload.cpp` is accepted, and a call selects another function than it
  should. At lines 15 and 25 the innermost block declares `pick(int, int)`
  without a default, so `pick(0)` can only call `pick(long)`.
- `rejected.cpp` is rejected. Each block gives its own declaration a default.

| | `overload.cpp` prints | `rejected.cpp` prints |
|---|---|---|
| clang++ 19 and 22, g++ 13 and 14; C++11, 17, 20 and 23 | 12 50 13 50 | 12 13 14 15 |
| front end | 12 12 13 13 | two errors: `redefinition of default argument` |

The compilers accept both programs without a warning at `-Wall -Wextra`.
Front end: pin 69eb598d4f (1.4.0). Its answer is the same at
`-fclang-compat=19` and 22 and in the four standards.

## Which record is wrong

`overload.records.txt` comes from

    kiln++ -std=c++20 -fclang-compat=19 -w -fsyntax-only -fdump-ast=ids \
        -fdump-ast-filter=a:: overload.cpp

The declaration of line 13 (`#d31`) is recorded with the default argument of
line 9: the same expression, `#e5`.

    | | `-FunctionDecl #d28 prev=#d22 used pick 'int (int, int)'
    | |   `-ParmVarDecl #d27 'int' cinit
    | |     `-IntegerLiteral #e5 'int' 12
    ...
      | `-FunctionDecl #d31 prev=#d28 used pick 'int (int, int)'
      |   `-ParmVarDecl #d30 'int' cinit
      |     `-IntegerLiteral #e5 'int' 12

(The `ParmVarDecl` lines of the first parameters are left out here.) The call of
line 15 is then recorded as a call of `#d31` with a `CXXDefaultArgExpr` of `#e5`.
The declaration of line 23 (`#d40`) has the default of line 20 (`#e29`) in the
same way.

`rejected.records.txt` is the front end's output for the second program.

## Where

`Sema::merge_default_args_in` (`crates/kiln_sema/src/decl.rs`). For a
block-scope declaration it takes the default arguments of the first
redeclaration `r` with `lexical_ctx(r) == Some(self.ctx)`. That context is the
enclosing function, not the block, so it is the same for all blocks of the
function.

Requested: a block-scope declaration merges default arguments only with a
declaration of the same block. Two declarations in one block must still merge
(`{ int pick(int, int = 12); int pick(int, int); pick(0); }` is valid and calls
`pick(0, 12)`).
