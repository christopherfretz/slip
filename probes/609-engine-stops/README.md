# Right programs that the judged engine keeps back

573 programs whose move from `legacy` to `acme` is right. The ordinary mode
publishes each of them; the judged engine publishes none. They are the
acceptance programs of later units.

- `engine-510.txt`: the list, one program a line: group, place and body,
  standard, the cause of the row that is not recorded, exit value.
- `engine-510-programs.txt`: the program texts, in the same order.

| group | programs | how the engine ends | cause |
|---|---|---|---|
| A | 378 | the gate rejects the reader: a template is not recorded completely and the recorded part differs | `undeclared_local`, a lambda in a written type (WP-643) |
| A | 90 | the same | `unsupported TypeView/VariableArray`, an array of variable length (WP-644) |
| A | 42 | the same | `unsupported local/closure-owner`, a lambda in an enumerator (WP-643) |
| E | 63 | nothing is rejected; the reader is not verified, and the engine asks for that | `unsupported local/deferred-exception-spec`, a defaulted destructor of a local class |

In group A the engine finds the unit of the row and still stops after one judge
pass, where the ordinary mode keeps the template and publishes the rest of the
move.

Measured with the engine of WP-584 (04f35af914) and WP-609 (f15772c768) merged,
`--judged-control --judge-rounds 40`, at Clang compatibility level 19. Group A
has 30 programs at C++17, 240 at C++20 and 240 at C++23; group E has 21 at each.
The engine without WP-609 publishes none of them either; it ends each one as
not verified and names no cause.

Every program returns 7 before the move, and has to return 7 after it.

To run one, write its files below one directory, compile the `.cpp` files with
that directory as an include path (`-I.`), and move with `src` as the owned
tree. `dep` holds headers that the migration may only read, and they open the
destination namespace already.
