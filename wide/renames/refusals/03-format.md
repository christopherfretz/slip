# `clang::format` to `format_clang`: the readers not accepted

42 readers not accepted; 325424 findings. Of the 2688 listed (at most 64 a reader): 2688 with equal pre and post hashes.

Findings of a reason other than a substitution: 0 in each of 42 readers.

Why the rule for fresh names does not hold:

- 42 readers: records fails: the preprocessor consumed the name, `format` at src/third-party/unittest/googletest/include/gtest/internal/gtest-port.h:755

| Reason, all findings | Findings |
|---|---:|
| `unaccounted.substitution.unaccounted` | 323544 |
| `unaccounted.substitution.row_unresolved` | 1796 |
| `unaccounted.substitution.unkeyed` | 84 |

| Kind, listed findings only | Reason | Findings |
|---|---|---:|
| `derived_indeterminate` | `unaccounted substitution/unaccounted` | 2604 |
| `derived_indeterminate` | `unaccounted substitution/unkeyed` | 84 |

Not waived: rule `r3`, reason `unaccounted substitution/row-unresolved`: 1796 keys of the kind satisfaction

| Reader | Findings | By reason | Keys not waived |
|---|---:|---|---|
| `unittests/Format/BracesInserterTest.cpp` | 3633 | substitution.unaccounted 3607; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/BracesRemoverTest.cpp` | 3633 | substitution.unaccounted 3607; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/CleanupTest.cpp` | 6859 | substitution.unaccounted 6793; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Format/ConfigParseTest.cpp` | 6419 | substitution.unaccounted 6353; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Format/DefinitionBlockSeparatorTest.cpp` | 3626 | substitution.unaccounted 3600; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatReplacementTest.cpp` | 6827 | substitution.unaccounted 6761; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Format/FormatTest.cpp` | 4359 | substitution.unaccounted 4333; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestCSharp.cpp` | 3647 | substitution.unaccounted 3621; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestComments.cpp` | 3669 | substitution.unaccounted 3643; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestJS.cpp` | 3553 | substitution.unaccounted 3527; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestJava.cpp` | 3638 | substitution.unaccounted 3612; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestJson.cpp` | 3544 | substitution.unaccounted 3518; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestMacroExpansion.cpp` | 3637 | substitution.unaccounted 3611; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestObjC.cpp` | 3662 | substitution.unaccounted 3636; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestProto.cpp` | 3542 | substitution.unaccounted 3516; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestRawStrings.cpp` | 6852 | substitution.unaccounted 6786; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Format/FormatTestSelective.cpp` | 3561 | substitution.unaccounted 3535; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestTableGen.cpp` | 3557 | substitution.unaccounted 3531; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestTextProto.cpp` | 3633 | substitution.unaccounted 3607; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTestVerilog.cpp` | 3668 | substitution.unaccounted 3642; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/FormatTokenSourceTest.cpp` | 7723 | substitution.unaccounted 7657; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Format/IntegerLiteralSeparatorTest.cpp` | 3663 | substitution.unaccounted 3637; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/MacroCallReconstructorTest.cpp` | 8845 | substitution.unaccounted 8768; substitution.row_unresolved 75; substitution.unkeyed 2 | 75 satisfaction |
| `unittests/Format/MacroExpanderTest.cpp` | 8010 | substitution.unaccounted 7944; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Format/MatchFilePathTest.cpp` | 1833 | substitution.unaccounted 1816; substitution.row_unresolved 15; substitution.unkeyed 2 | 15 satisfaction |
| `unittests/Format/NamespaceEndCommentsFixerTest.cpp` | 3558 | substitution.unaccounted 3532; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/ObjCPropertyAttributeOrderFixerTest.cpp` | 7767 | substitution.unaccounted 7701; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Format/QualifierFixerTest.cpp` | 7834 | substitution.unaccounted 7768; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Format/SortImportsTestJS.cpp` | 3562 | substitution.unaccounted 3536; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/SortImportsTestJava.cpp` | 3558 | substitution.unaccounted 3532; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/SortIncludesTest.cpp` | 3669 | substitution.unaccounted 3643; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Format/TokenAnnotatorTest.cpp` | 7838 | substitution.unaccounted 7772; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Format/UsingDeclarationsSorterTest.cpp` | 3554 | substitution.unaccounted 3528; substitution.row_unresolved 24; substitution.unkeyed 2 | 24 satisfaction |
| `unittests/Rename/RenameAliasTest.cpp` | 21214 | substitution.unaccounted 21146; substitution.row_unresolved 66; substitution.unkeyed 2 | 66 satisfaction |
| `unittests/Rename/RenameClassTest.cpp` | 21370 | substitution.unaccounted 21302; substitution.row_unresolved 66; substitution.unkeyed 2 | 66 satisfaction |
| `unittests/Rename/RenameEnumTest.cpp` | 21214 | substitution.unaccounted 21146; substitution.row_unresolved 66; substitution.unkeyed 2 | 66 satisfaction |
| `unittests/Rename/RenameFunctionTest.cpp` | 20812 | substitution.unaccounted 20744; substitution.row_unresolved 66; substitution.unkeyed 2 | 66 satisfaction |
| `unittests/Rename/RenameMemberTest.cpp` | 21214 | substitution.unaccounted 21146; substitution.row_unresolved 66; substitution.unkeyed 2 | 66 satisfaction |
| `unittests/Tooling/HeaderIncludesTest.cpp` | 6870 | substitution.unaccounted 6804; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Tooling/RefactoringActionRulesTest.cpp` | 14671 | substitution.unaccounted 14605; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Tooling/RefactoringTest.cpp` | 18988 | substitution.unaccounted 18922; substitution.row_unresolved 64; substitution.unkeyed 2 | 64 satisfaction |
| `unittests/Tooling/TransformerTest.cpp` | 22138 | substitution.unaccounted 22056; substitution.row_unresolved 80; substitution.unkeyed 2 | 80 satisfaction |

## Reduced to one line

All 42 readers are unit tests that include googletest. Its `gtest-port.h:755` has `#if GTEST_HAVE_ATTRIBUTE_(format)`,
which is `__has_attribute(format)`. There `format` is the name of an attribute, not a name that is looked up. The rule
for fresh names (`spec/landed/verify/WP-948.md`) counts it as a use of the old name ("the preprocessor consumed the
name", `Fate::Invoked` in `crates/slip_kiln/src/fresh_name.rs`), so the reader's undecided rows, which are equal on both
sides, are not accepted.

[`has-attribute.cpp`](has-attribute.cpp) shows it with one unit (`-std=gnu++23`, libstdc++ 13):

| Program | Findings | End |
|---|---:|---|
| as it is | 269 | exit 1, `not_verified`, same reason at line 2 |
| without its first five lines (the `__has_attribute` test) | 269 | exit 0, `verified_by_outcome` by the fresh-name rule |

By my reading any rename of an entity whose old name is also the name of an attribute that a header asks for in this
way meets the same refusal (`format`, `unused`, `noreturn`, ...). Only `format` was tried.
