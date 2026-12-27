# The five causes that hold the most entities, with the reach rule on

Same corpus, compiler, level, library and closed world as `figures.md`. Counted on the final plan (`holds-by-cause.tsv`; one by one: `holds-entities.tsv`). 499 of the 861 entities are held; 29 more stay for a tie (16 `primary_to_dependent`, 13 `dependent_to_primary`). A judgment number is a line of `judgments.tsv`. "After" places are of that judgment's image.

`holds-by-cause.tsv` gives all entities of one stay to each cause of that stay, so it shows 411 twice (one stay, two readers) and 68 twice (one stay, two readers). They are taken apart below as far as the log does it.

## 1. 411 entities: the second judge, `the entity map does not tell whether it moved`

- Readers `src/clang/unittests/Basic/SourceManagerTest.cpp` (407 movers held back) and `src/clang/unittests/Basic/DiagnosticTest.cpp` (185); the two sets overlap. Held after judgment 16 (`inputs`: everything they read). Both compile. Verify rejects them for rows that it cannot decide, and the second judge does not release them. The table names the finding (`Removed`, `DerivedIndeterminate`), the log the second judge's word.
- First symbol, `SourceManagerTest.cpp`: `_ZNSt4pairIN5clang14SourceLocationEN4llvm9StringRefEEC2IS1_S3_TnNSt9enable_ifIXsr6__and_ISt37__is_implicitly_default_constructibleIT_ES7_IT0_EEE5valueEbE4typeELb1EEEv{C2}`, the default constructor of `std::pair<clang::SourceLocation, llvm::StringRef>`.
- First symbol, `DiagnosticTest.cpp`: `_ZNSt5tupleIJPN4llvm13ErrorInfoBaseESt14default_deleteIS1_EEEC2IRS2_S3_IN5clang15DiagnosticErrorEETnNSt9enable_ifIXclsr4_TCCIXntcl14__is_alloc_argIT_EEEEE29__is_implicitly_constructibleISC_T0_EEEbE4typeELb1EEEOSC_OSD_{C2}`, a constructor of `std::tuple<llvm::ErrorInfoBase *, std::default_delete<llvm::ErrorInfoBase>>` made with a `std::default_delete<clang::DiagnosticError>`.
- What the two symbols share: each is a constructor template of a library class with a defaulted non-type parameter of type `enable_if<...>::type`, made for a `clang` class. Whether that is why the entity map has no answer: not known from the rows; answered with small programs in `../small/README.md`, (a) and (b).

## 2. 55 entities: `use of undeclared identifier 'OMPC_SCHEDULE_static'`

- Reader `src/clang/lib/Basic/OpenMPKinds.cpp`; held after judgment 22 (`inputs`).
- After, `src/clang/include/clang/Basic/OpenMPKinds.def:91:1`: `OPENMP_SCHEDULE_KIND(static)`
- Source: `OpenMPKinds.cpp:38` and `:276` make the name by pasting, `OMPC_SCHEDULE_##Name`. Why the pasted name does not find its enumerator in the image: not known from the rows; `../small/README.md` (c) shows it as a cost of the reach rule, which holds the function while the enumeration moves. Run A did not have this cause.

## 3. 13 entities: `no member named 'NUM_BUILTIN_DRIVER_DIAGNOSTICS' in namespace 'clang::diag'`

- Reader `src/clang/lib/Basic/DiagnosticIDs.cpp`; held after judgment 22 (`inputs`), in one stay with cause 2.
- After, `src/clang/lib/Basic/DiagnosticIDs.cpp:168:1`: `VALIDATE_DIAG_SIZE(DRIVER)`
- Source: the macro at `DiagnosticIDs.cpp:158` pastes `diag::NUM_BUILTIN_##NAME##_DIAGNOSTICS`. As in run A.

## 4. 9 entities: `reach`, the rule itself

- Found only through `SourceLocation` (5, plan 4): `operator!=`, `<`, `>`, `<=`, `>=`.
- Found only through `DiagnosticsEngine` (1, plan 4): `scanSourceForDependencyDirectives`.
- Found only through `LangOptions` and its base (2, plan 8): `isFunctionLocalStringLiteralMacro`, `getOpenMPSimpleClauseType`. Through these and `Token` (1, plan 8): `tokenIsLikeStringLiteral`.
- Example, `SourceLocation.h:193`: `inline bool operator!=(const SourceLocation &LHS, const SourceLocation &RHS)`.

## 5. 4 entities named by an error of a reader (`diagnostic`), no cause text in the result

`TargetOptions`, `isASCII(char)` (judgment 2), `encodeOpenCLVersion` (14), `targets::DarwinTargetInfo` (18). Example, judgment 14, 41 readers:

- After, `src/clang/include/clang/Basic/OpenCLOptions.h:62:26`: `OpenCLVersionID Code = encodeOpenCLVersion(CLVer);`; error `use of undeclared identifier 'encodeOpenCLVersion'`.
- Source: the function is in an unnamed namespace inside `clang`. Why the use was not given a new spelling: not known from the rows.

# Run A's five causes, here

| run A's cause | run A | here |
|---|---|---|
| 1. `invalid operands ... SourceLocation`, `TokenLexer.cpp:1030` | 371 | **gone: 0 entities, and `TokenLexer.cpp:1030` is in no judgment.** The error text is only in judgments 9 and 10, for `operator==` (`missed-by-the-rule.md`). Of the operators, `!=`, `<`, `>`, `<=`, `>=` are held by `reach` and `==` by `lookup_apart`: 6 entities in all |
| 2. `the entity map does not tell whether it moved`, first at `addCygMingDefines...CCs` | 203 | the symbol is gone (0; the source change). The same words now hold 411 through two other readers, cause 1 above |
| 3. `NUM_BUILTIN_DRIVER_DIAGNOSTICS` | 13 | still there, 13 |
| 4. `diagnostic` | 5 | still there, 4 (`arch_names` is not held) |
| 5. `lookup_apart` / `refused_name` | 4 / 4 | 2 (`operator==`, `targets::getDarwinDefines`) / 2 (`OpenCLVersionID`, `isOpenCLVersionContainedInMask`) |

`TargetInfo.h:255` / `FloatModeKind` is in no judgment and in no line of the log.
