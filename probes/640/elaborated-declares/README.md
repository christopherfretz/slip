# A class that only an elaborated-type-specifier declares

`struct Q *p;` declares the class `Q` when no `Q` is known. Request: the
front end's lists name that declaration where it is written, before the
declarator, as clang's do. Two lists need it: the declarations of a
declaration statement, and the members of a class.

Measured with clang 19.1, gcc 14 and Kiln `ec5500e907`. The AST dumps of
Kiln `93c1f65b63` are identical.

- `measured-scope.txt` (`scope.sh`): where the name can be found, C++17/20/23
- `measured-dumps.txt` (`dumps.sh`): what both AST dumps list, C++20
- `measured-tree.txt` (`decls.rs`): the front end's tree through its
  accessors, the same at C++17, 20 and 23

## The scope

Clause: [dcl.type.elab]/4, "the nearest enclosing namespace or block scope".
The clause is cited from memory of C++23 wording. The table is measured, and
the three compilers agree on every line of it.

| Program | `X` belongs to |
|---|---|
| `block*.cpp` | the block |
| `member.cpp`, a class body outside its namespace | `legacy`, not the global namespace and not `A` |
| `parameter.cpp`, `return_type.cpp` | the namespace `n` |
| `block_function.cpp`, a parameter of a function declared in a block | the block |

Kiln's semantic context is the right one in every program.

## What is listed today

"Unlisted" means that the class exists in the tree, with its context, and
that no declaration statement names it. The last column is Slip's digest of
the enclosing function, from `slip units` on the plan of each program, C++20.

| Program | clang lists the class | Kiln | Digest |
|---|---|---|---|
| `block.cpp` | in the statement, before `p` | **unlisted** | indeterminate |
| `block_two_declarators.cpp` | once, before `p` and `q` | **unlisted** | indeterminate |
| `block_typedef.cpp`, `typedef` and `using` | in each statement, before the name | **unlisted** | indeterminate |
| `block_for.cpp` | in the init statement, before `p` | **unlisted** | indeterminate |
| `block_defined_later.cpp` | in both statements | **first one unlisted**, the definition listed | determinate |
| `block_cast.cpp`, `(struct Q *)0` | nowhere | unlisted | indeterminate |
| `block_if.cpp`, `if (struct Q *p = ...)` | nowhere | unlisted | indeterminate |
| `block_function.cpp`, `void g(struct P *);` | nowhere | unlisted | indeterminate |
| `block_known.cpp` | nothing new is declared | the same | determinate |

| Program | clang lists the class | Kiln |
|---|---|---|
| `member.cpp`, `member_in_namespace.cpp` | in the class body, before `p` | **in the namespace**, not in the class body |
| `member_function.cpp`, return and parameter type | in the class body, before the function | **in the namespace**, after the class |
| `member_known.cpp` | nothing new is declared | the same |
| `parameter.cpp`, `return_type.cpp` | in the namespace, before the function | the same |
| `parameter_known.cpp`, `return_type_known.cpp` | nothing new is declared | the same |

**Following clang does not cover three programs.** In `block_cast.cpp`,
`block_if.cpp` and `block_function.cpp` clang lists the class nowhere. If
Kiln lists exactly what clang does, these functions stay indeterminate.

In `member.cpp` Kiln's lexical context of `Y` is `legacy`, although `Y` is
written in the body of `N` at the top of the file. Nothing in the tree's lists
says so. `-fkiln-dump-decl-extents` has the written place of the class in
`block.cpp`, `block_two_declarators.cpp`, `block_cast.cpp` and `member.cpp`,
the four programs it was run on.

## The accessors expected

No new accessor. These two would return the class where it is written:

- `decl_stmt_decls(s)`, the declarations of a declaration statement: the
  class first, then the declarators in order. Once per statement that declares
  it. A `struct Q { ... } x;` is listed this way today.
- `members(c)`, the lexical members of a class: the class before the member
  whose specifiers or parameters declare it. `lexical_ctx` of the class is then
  `c`, and its semantic context stays the namespace.

For the three programs above there is no statement to list the class in, or
clang lists nothing. What is needed there is a way to find the classes that a
block declares, in the order written. Its form is open.

Not tried: whether Slip's digests become determinate with these lists. Its
numbering reads the declaration statements, so it is expected.
