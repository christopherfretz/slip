# `clang::TargetOptions` to `TargetOptions_clang`: the readers not accepted

22 readers not accepted; 461425 findings. Of the 1408 listed (at most 64 a reader): 1408 with equal pre and post hashes.

Findings of a reason other than a substitution: 1 in each of 19 readers, 3 in each of 3 readers.

Why the rule for fresh names does not hold:

- 19 readers: all four conditions hold, but the rule decided no keys: it takes a reader only when every finding is a substitution; other reasons here: `unaccounted.kiln.spec_row_miss`
- 3 readers: all four conditions hold, but the rule decided no keys: it takes a reader only when every finding is a substitution; other reasons here: `unaccounted.kiln.spec_row_miss`, `unaccounted.paramdata.flags_default_arg_pending`

| Reason, all findings | Findings |
|---|---:|
| `unaccounted.substitution.unaccounted` | 459972 |
| `unaccounted.substitution.row_unresolved` | 1381 |
| `unaccounted.substitution.unkeyed` | 44 |
| `unaccounted.kiln.spec_row_miss` | 22 |
| `unaccounted.paramdata.flags_default_arg_pending` | 6 |

| Kind, listed findings only | Reason | Findings |
|---|---|---:|
| `derived_indeterminate` | `unaccounted substitution/unaccounted` | 1361 |
| `derived_indeterminate` | `unaccounted substitution/unkeyed` | 44 |
| `indeterminate` | `unaccounted ParamData/flags-default-arg-pending` | 3 |

Not waived: rule `r3`, reason `unaccounted substitution/row-unresolved`: 1381 keys of the kind satisfaction

| Reader | Findings | By reason | Keys not waived |
|---|---:|---|---|
| `examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp` | 29911 | substitution.unaccounted 29832; substitution.row_unresolved 74; paramdata.flags_default_arg_pending 2; substitution.unkeyed 2; kiln.spec_row_miss 1 | 74 satisfaction |
| `lib/CodeGen/BackendUtil.cpp` | 29658 | substitution.unaccounted 29586; substitution.row_unresolved 67; paramdata.flags_default_arg_pending 2; substitution.unkeyed 2; kiln.spec_row_miss 1 | 67 satisfaction |
| `lib/CodeGen/CodeGenAction.cpp` | 36350 | substitution.unaccounted 36266; substitution.row_unresolved 79; paramdata.flags_default_arg_pending 2; substitution.unkeyed 2; kiln.spec_row_miss 1 | 79 satisfaction |
| `lib/StaticAnalyzer/Checkers/CStringSyntaxChecker.cpp` | 15353 | substitution.unaccounted 15292; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/CallAndMessageChecker.cpp` | 14947 | substitution.unaccounted 14886; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/CheckObjCDealloc.cpp` | 15162 | substitution.unaccounted 15101; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/DereferenceChecker.cpp` | 14905 | substitution.unaccounted 14844; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/MacOSXAPIChecker.cpp` | 14812 | substitution.unaccounted 14751; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/MallocChecker.cpp` | 20772 | substitution.unaccounted 20705; substitution.row_unresolved 64; substitution.unkeyed 2; kiln.spec_row_miss 1 | 64 satisfaction |
| `lib/StaticAnalyzer/Checkers/UnixAPIChecker.cpp` | 14966 | substitution.unaccounted 14905; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `unittests/Analysis/FlowSensitive/TestingSupportTest.cpp` | 22793 | substitution.unaccounted 22722; substitution.row_unresolved 68; substitution.unkeyed 2; kiln.spec_row_miss 1 | 68 satisfaction |
| `unittests/Interpreter/InterpreterExtensionsTest.cpp` | 26972 | substitution.unaccounted 26896; substitution.row_unresolved 73; substitution.unkeyed 2; kiln.spec_row_miss 1 | 73 satisfaction |
| `unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp` | 23660 | substitution.unaccounted 23593; substitution.row_unresolved 64; substitution.unkeyed 2; kiln.spec_row_miss 1 | 64 satisfaction |
| `unittests/StaticAnalyzer/CallDescriptionTest.cpp` | 23717 | substitution.unaccounted 23650; substitution.row_unresolved 64; substitution.unkeyed 2; kiln.spec_row_miss 1 | 64 satisfaction |
| `unittests/StaticAnalyzer/CallEventTest.cpp` | 18334 | substitution.unaccounted 18273; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `unittests/StaticAnalyzer/ExprEngineVisitTest.cpp` | 18482 | substitution.unaccounted 18421; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp` | 23657 | substitution.unaccounted 23590; substitution.row_unresolved 64; substitution.unkeyed 2; kiln.spec_row_miss 1 | 64 satisfaction |
| `unittests/StaticAnalyzer/IsCLibraryFunctionTest.cpp` | 21340 | substitution.unaccounted 21277; substitution.row_unresolved 60; substitution.unkeyed 2; kiln.spec_row_miss 1 | 60 satisfaction |
| `unittests/StaticAnalyzer/MemRegionDescriptiveNameTest.cpp` | 18563 | substitution.unaccounted 18498; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `unittests/StaticAnalyzer/NoStateChangeFuncVisitorTest.cpp` | 18869 | substitution.unaccounted 18804; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `unittests/StaticAnalyzer/RegisterCustomCheckersTest.cpp` | 19836 | substitution.unaccounted 19775; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `unittests/StaticAnalyzer/TestReturnValueUnderConstruction.cpp` | 18366 | substitution.unaccounted 18305; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |

## What refuses them

The four conditions of the fresh-name rule hold in all 22. The rule still takes a reader only when EVERY finding of it is
an equal key with an unaccounted substitution (`decided_by_records` in `crates/slip_verify/src/run.rs`: the rule's keys
must equal the findings). Counted over all 567 readers that did not come out unchanged:

| Readers | Accepted | With a `kiln/spec-row-miss` finding | Keys the rule decided |
|---:|---|---:|---|
| 545 | yes | 0 | all |
| 22 | no | 22 (one finding each) | 0 |

Three of the 22 also have two findings `ParamData/flags-default-arg-pending` each. So one to three findings of
another reason in a reader of 14,812 to 36,350 findings refuse the reader, although every listed finding has equal hashes
on both sides. The other tier, by outcome, can waive `kiln/spec-row-miss` for an operand unit, but by the "not waived"
line above it is stopped by the `row-unresolved` keys, which the fresh-name rule would have taken. Neither tier takes both.

Seventeen of the 22 include the static analyzer's `CheckerContext.h`, and none of the 545 does. Which declaration there
has the miss was not looked for. This was read from the shards and the code, not reduced to a small program.
