Three kinds of place stop it. One such place refuses its name, and one refused name refuses all ten.

- **`site_refused macro_body`**: the name is a token of a macro's own body, e.g. `case Type::Class:` in a `#define TYPE(Class, Base)`.
- **`site_refused pasted`**: the name is made by `##`: `TYPE(Pointer, Type)` in `TypeNodes.inc`, where the macros write `Class##Type`.
- **`divergent`**: `friend class ConstantExpr;` in `Stmt.h` (also `UnaryOperator`, `BinaryOperator`). `Stmt.h` does not declare these classes
  before. In a unit that has seen a declaration the edit is tied to that class; in a unit where the friend declaration is the first mention it is
  plain text. The bytes are the same, `X_clang`, but the rule of `spec/edits.md` counts them as two different edits. `examples/friend-first` shows it
  in three lines; with `class ConstantExpr;` above it, the same rename is `verified`.

`examples/run.sh SLIP friend-first WORK ConstantExpr` and `examples/run.sh SLIP macros WORK Type PointerType BinaryOperator Value` show all three
kinds without clang. No option passes such a place (`--allow-partial` is about units that are not selected). So a split into five and five would be
refused as well: of the ten, only `StringLiteral` has no such place. It gets a run of its own.
