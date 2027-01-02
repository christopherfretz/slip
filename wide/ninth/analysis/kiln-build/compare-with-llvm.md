| Tree | Objects built | Failed | Links built | Failed | CPU, min | Median object, s | Slowest object, s | Largest compile, MiB | From first to last compile, min |
|---|---|---|---|---|---|---|---|---|---|
| unmoved | 3007 | 1 | 59 | 0 | 325 | 4.4 | 423 | 1063 | 23.2 |
| moved | 3007 | 1 | 59 | 0 | 331 | 4.5 | 446 | 1087 | 23.6 |

### Objects that build unmoved and not moved: 0


### Objects that build moved and not unmoved: 0


### Objects that fail in both: 1

| Output | First error, unmoved | First error, moved |
|---|---|---|
| lib/Target/X86/CMakeFiles/LLVMX86CodeGen.dir/X86RegisterInfo.cpp.o | stopped by hand after 7 minutes; left alone it ends in `stack overflow` after 10 | the same |

### Objects tried in one tree only: 0



### Links that build unmoved and not moved: 0


### Links that build moved and not unmoved: 0


### Links that fail in both: 0


### Links tried in one tree only: 0


## Tests

- unmoved: {'passed': 18214, 'failed': 1}
- moved: {'passed': 18191, 'ended with -11': 15, 'failed': 1}

### Tests with another result: 38

| Program | Test | Unmoved | Moved |
|---|---|---|---|
| ClangReplInterpreterExceptionTests | InterpreterExceptionTest.CatchException | passed | - |
| ClangReplInterpreterExceptionTests | shard 0 | - | ended with -11 |
| ClangReplInterpreterTests | CodeCompletionTest.CompFunDeclsNoError | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.Methods | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.MethodsInvocations | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.MultipleArguments | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.NestedInvocations | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.Sanity | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.SanityClasses | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.SanityNoneValid | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.SubClassing | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.TemplateFunctions | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.TwoDecls | passed | - |
| ClangReplInterpreterTests | CodeCompletionTest.TypedDirected | passed | - |
| ClangReplInterpreterTests | IncrementalProcessingTest.EmitCXXGlobalInitFunc | passed | - |
| ClangReplInterpreterTests | InterpreterExtensionsTest.FindRuntimeInterface | passed | - |
| ClangReplInterpreterTests | InterpreterTest.DeclsAndStatements | passed | - |
| ClangReplInterpreterTests | InterpreterTest.Errors | passed | - |
| ClangReplInterpreterTests | InterpreterTest.FindMangledNameSymbol | passed | - |
| ClangReplInterpreterTests | InterpreterTest.IncrementalInputTopLevelDecls | passed | - |
| ClangReplInterpreterTests | InterpreterTest.InstantiateTemplate | passed | - |
| ClangReplInterpreterTests | InterpreterTest.Sanity | passed | - |
| ClangReplInterpreterTests | InterpreterTest.UndoCommand | passed | - |
| ClangReplInterpreterTests | InterpreterTest.Value | passed | - |
| ClangReplInterpreterTests | shard 0 | - | ended with -11 |
| ClangReplInterpreterTests | shard 1 | - | ended with -11 |
| ClangReplInterpreterTests | shard 10 | - | ended with -11 |
| ClangReplInterpreterTests | shard 11 | - | ended with -11 |
| ClangReplInterpreterTests | shard 14 | - | ended with -11 |
| ClangReplInterpreterTests | shard 15 | - | ended with -11 |
| ClangReplInterpreterTests | shard 2 | - | ended with -11 |
| ClangReplInterpreterTests | shard 3 | - | ended with -11 |
| ClangReplInterpreterTests | shard 4 | - | ended with -11 |
| ClangReplInterpreterTests | shard 5 | - | ended with -11 |
| ClangReplInterpreterTests | shard 6 | - | ended with -11 |
| ClangReplInterpreterTests | shard 7 | - | ended with -11 |
| ClangReplInterpreterTests | shard 8 | - | ended with -11 |
| ClangReplInterpreterTests | shard 9 | - | ended with -11 |

### Tests not passed in both: 1

| Program | Test | Result |
|---|---|---|
| ASTTests | ASTNodeKind.Name | failed |
