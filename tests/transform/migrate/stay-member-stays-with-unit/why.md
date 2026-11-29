09 §2, §4, §5.1 M4/M5: a class with all its members is one unit of movement, and
an out-of-line member definition belongs to the unit of the class it defines.
Pre-image: `legacy::Unit` (pinned by S3) declares `Inner`, `a()`, and `b()`;
`Unit::a()` is defined in a second `namespace legacy` block alongside `mover()`,
and `Unit::b()` is defined out of line at global scope.
Post-image: `Unit` and `Unit::a()` stay in `legacy` (wrapped by M4); `Unit::b()`
keeps its `legacy::Unit::` qualifier (M5/R2(a)); `mover()` moves to `acme`.
Wrong edit: moving `Unit::a()` into `acme` fails to compile.
