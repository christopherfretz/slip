# Places that the map does not know

43 tokens of the ten classes are in code that no unit of this build parses: an `assert` or a debug function in a build without assertions. Slip has no
claim for them, so neither a run nor its map names them as ours. For `StringLiteral`, the one name that reached the image, the run lists 30 places
left; one is ours (`ASTReaderStmt.cpp:681`), the others are `llvm::StringLiteral`, names of tests and the like.

They matter: two are in headers that nearly every unit reads (`Type.h:8596`, `Type.h:8607`) and one is in `ExprCXX.h:3051`, so with assertions on nearly
every unit would fail. They were found by compiling all 1,242 units with `-UNDEBUG` (`gcc-all.sh ROOT OUT -UNDEBUG`), and are changed by hand in the last patch,
`29-assertions-by-hand.patch`. Each is a line of kind N in [HAND.md](HAND.md).

After all patches, with `-UNDEBUG`, 1,240 of the 1,242 units have no error. Two files still fail: `ASTReader.cpp:4268` and `ModuleMap.cpp:480` to `485` and `946`. Both are `Module`, an older rename (patch
`06`); they fail in the same way on the tree before this unit.

| Name | Places left |
|---|---:|
| `BinaryOperator` | 16 |
| `UnaryOperator` | 10 |
| `VectorType` | 6 |
| `PointerType` | 4 |
| `Type` | 2 |
| `ArrayType` | 2 |
| `StringLiteral` | 1 |
| `FunctionType` | 1 |
| `ConstantExpr` | 1 |

What still has an old name and is meant to:

- The lists `StmtNodes.inc`, `TypeNodes.inc`, `StmtDataCollectors.inc` and the calls of `DEF_TRAVERSE_*`, `KIND_TO_KIND_ID` and `SKIP`: there it is the name of a
  node, from which `VisitBinaryOperator`, `BinaryOperatorClass`, `PointerTypeLoc` are made. No generated file is changed.
- `clang::dataflow::Value` (another class), members and enumerators called `Type` or `Value`, `llvm::` names, the classes of the TableGen tools in `utils/`.
- Comments, strings (`#CLASS` prints the old name, as before) and `utils/ClangVisualizers/clang.natvis`, which names `clang::Type` and `clang::PointerType`
  for a debugger. Not changed.
