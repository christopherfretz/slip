# Turn 6 stays

**Two independent S2 roots explain the six symptoms.** The three
`SourceLocation` failures and both opening reports trace to
`clang::IncrementalParser`. The four-reader failure at `CXCursor.h:284`
traces to the separate `clang::cxcursor::operator==`. Neither root
requires a change of spelling to explain the failure. The class or
function stays while the operator that needs to be found moves to a
different namespace, or vice versa.

**45 additional units cover the current 176 S2 entries**, taking 367
readers to 412. All definitions were found in the full Clang 19.1.7
tree. The two units most directly implicated are
`lib/Interpreter/IncrementalParser.cpp` and `tools/libclang/CXCursor.cpp`.
The next step has further dependencies, listed separately below.
This is a read of the saved first judgment and source only. No reader
was rerun. Paths below are relative to `clang/` unless marked otherwise.

## What stayed

| First rule | Explanation entries | Owned namespace-scope units |
| --- | ---: | ---: |
| S1 dependency | 900 | 0 |
| S2 missing definition | 176 | 176 |
| S6 pin | 74 | 74 |
| S7 | 599 | 567 |
| PhysicalFriend | 84 | 84 |
| Total | 1,833 | 901 |

The fold planned 5,393 movers and 901 stayers. The final explanation
also records the movers as abandoned after the failed judgment. They
are excluded above. The 32 other S7 entries are member specializations.
I joined the two stay explanations by entity key, followed each
S7 and PhysicalFriend witness, and checked ownership, definitions,
opening members and uses in the 367 saved first plan shards. The first
fold already had the same S2 and propagated entries. The second added
74 S6 pins. Those pins are separate from the initial propagation.

S2 covers 68 free functions and 108 classes. The latter account for
329 missing member bodies (251 virtual and 78 other used members).
Of the classes, 83 have only virtual holds, 16 only other used members
and nine both. The short explanation lists at most three examples
from the first applicable member group. The saved facts supply the
full counts. The source lookup checked every holding member against
its definition unit. A class may already have its class body in a
header and still be held by an out-of-line member.

Only eight S2 roots have recorded followers. `IncrementalParser` has
two direct followers and 672 in total (589 S7 and 83 PhysicalFriend,
642 owned units). The seven others together have 11. The per-root table
at the end includes zeros.

## How the largest group propagates

1. `lib/Interpreter/IncrementalParser.h:40` declares the class. The
   missing virtuals are the destructor (header 71, implementation 237)
   and `Parse` (79, 306). The other four are the constructor taking
   `Interpreter &` (68, 202), `getCodeGen` (74, 193), `GetMangledName`
   (83, 422) and `CleanUpPTU` (85, 388). All are defined in the
   excluded `lib/Interpreter/IncrementalParser.cpp`.
2. `include/clang/AST/ASTContext.h:496` and `AST/Redeclarable.h:196`
   both say `friend class IncrementalParser;`. These are the two direct
   S7 dependent-to-primary links.
3. Inside `ASTContext`, `AST/ASTContext.h:492` names friend `ASTReader`
   and 493 names friend `ASTWriter`. Both follow through S7
   primary-to-dependent.
4. Inside `SourceLocation`, `Basic/SourceLocation.h:89` names friend
   `ASTReader` and 90 names friend `ASTWriter`. The stored S7
   dependent-to-primary witness is the writer. The reader supplies a
   parallel tie in the text. All these header paths start at
   `include/clang/`.
5. The image keeps the class at line 88 in `clang` but puts free
   `==`, `!=` and `<` at 189, 193 and 199 in `llvm`. Argument-dependent
   lookup for the class does not search `llvm`. The three failing
   expressions are `LocStart != getLocation()` at `AST/Decl.h:526`
   (239 readers), `__b < __a` at libstdc++ 13 `bits/stl_algobase.h:238`
   (207), and `Expansion.getEnd() == Range.getEnd()` at
   `Basic/SourceManager.h:1232` (145). Counts overlap.

### The openings

I grouped the saved opening members by source offset and entity key,
then intersected them with the first fold's stay graph. This checks
the complete counts beyond the eight examples printed for each item.

| Opening | Holders in the IncrementalParser group | Other initial holders | Distinct keys in the group | Later item subjects |
| --- | ---: | ---: | ---: | ---: |
| `AST/ASTFwd.h:17` | 555 (1 S2, 524 S7, 30 PhysicalFriend) | 0 | 485 | 74 |
| `AST/Type.h:111` | 222 (166 S7, 56 PhysicalFriend) | 0 | 221 | 2 |

The 74 ASTFwd subjects match the S6 pins. Both Type subjects,
`DeducedType` and `BoundsAttributedType`, are among those same 74.
Holder occurrences and later pinned entities describe different sides
of each `stay_not_honoured` report.

### The separate CXCursor cause

Yes. In the image of `tools/libclang/CXCursor.h`, line 282 still
declares `operator==(CXCursor, CXCursor)` inside `clang::cxcursor`.
It is S2 declared-only, defined at `tools/libclang/CXCursor.cpp:1303`.
The inline `operator!=` at 284 moves to `llvm::cxcursor` and still
evaluates `!(X == Y)`. The global C type supplies no association with
`clang::cxcursor`. This S2 root has zero followers.

## First addition for the current S2 set

All 45 units below have compilation database commands. None of them is in the 367. Three were among the four excluded Interpreter cases in turn 6, so the expansion needs the new Kiln pin. The fourth, the IncrementalCompilerBuilder test, defines no current S2 entity.

| Unit to add, relative to `clang/` | S2 roots covered |
| --- | ---: |
| `lib/CodeGen/CodeGenAction.cpp` | 7 |
| `lib/CodeGen/ModuleBuilder.cpp` | 1 |
| `lib/CodeGen/ObjectFilePCHContainerOperations.cpp` | 2 |
| `lib/Driver/Action.cpp` | 26 |
| `lib/Driver/Compilation.cpp` | 1 |
| `lib/Driver/Driver.cpp` | 1 |
| `lib/Driver/DriverOptions.cpp` | 1 |
| `lib/Driver/Job.cpp` | 3 |
| `lib/Driver/OptionUtils.cpp` | 2 |
| `lib/Driver/Tool.cpp` | 1 |
| `lib/Driver/ToolChain.cpp` | 1 |
| `lib/Frontend/ASTMerge.cpp` | 1 |
| `lib/Frontend/ASTUnit.cpp` | 1 |
| `lib/Frontend/CompilerInstance.cpp` | 1 |
| `lib/Frontend/CompilerInvocation.cpp` | 3 |
| `lib/Frontend/CreateInvocationFromCommandLine.cpp` | 1 |
| `lib/Frontend/DependencyFile.cpp` | 2 |
| `lib/Frontend/DiagnosticRenderer.cpp` | 2 |
| `lib/Frontend/FrontendAction.cpp` | 5 |
| `lib/Frontend/FrontendActions.cpp` | 24 |
| `lib/Frontend/InterfaceStubFunctionsConsumer.cpp` | 1 |
| `lib/Frontend/ModuleDependencyCollector.cpp` | 1 |
| `lib/Frontend/MultiplexConsumer.cpp` | 2 |
| `lib/Frontend/PrecompiledPreamble.cpp` | 2 |
| `lib/Frontend/SerializedDiagnosticReader.cpp` | 2 |
| `lib/Frontend/TextDiagnosticBuffer.cpp` | 1 |
| `lib/Frontend/TextDiagnosticPrinter.cpp` | 1 |
| `lib/Index/CommentToXML.cpp` | 1 |
| `lib/Index/IndexSymbol.cpp` | 1 |
| `lib/Index/IndexingAction.cpp` | 2 |
| `lib/Interpreter/CodeCompletion.cpp` | 1 |
| `lib/Interpreter/DeviceOffload.cpp` | 1 |
| `lib/Interpreter/IncrementalExecutor.cpp` | 1 |
| `lib/Interpreter/IncrementalParser.cpp` | 1 |
| `lib/Interpreter/InterpreterUtils.cpp` | 2 |
| `lib/Interpreter/Value.cpp` | 1 |
| `lib/Serialization/ASTCommon.cpp` | 1 |
| `lib/Serialization/ASTReader.cpp` | 1 |
| `lib/Serialization/ModuleFileExtension.cpp` | 3 |
| `lib/Serialization/PCHContainerOperations.cpp` | 3 |
| `tools/libclang/CIndexUSRs.cpp` | 1 |
| `tools/libclang/CIndexer.cpp` | 2 |
| `tools/libclang/CXCursor.cpp` | 50 |
| `tools/libclang/CXString.cpp` | 7 |
| `tools/libclang/CXType.cpp` | 1 |

## One further step, by reading source

**The 45 do not close the graph.** The table gives one direct call or construction per additional definition file, all outside the 367 + 45. It includes the frontend action and serialization paths and the platform toolchains constructed by the driver. These are source-level candidates. This check matched explicit calls and constructors to out-of-line bodies in the full tree, with no expansion of the database or new survey. It cannot measure the next S2 set. Conditional compilation, overload selection, use inside template bodies and newly visible virtual members may change it. The 69 files are a lower bound on identified source dependencies. Future S2 counts remain unknown. No calls out of this second list were followed.

| Caller in the 45 | Example reference | Further definition |
| --- | --- | --- |
| `lib/CodeGen/CodeGenAction.cpp:352` | `EmbedBitcode` | `lib/CodeGen/BackendUtil.cpp:1358` |
| `lib/CodeGen/CodeGenAction.cpp:240` | `CodeGen::mergeDefaultFunctionDefinitionAttributes` | `lib/CodeGen/CGCall.cpp:2049` |
| `lib/CodeGen/ModuleBuilder.cpp:164` | `CodeGenModule::CodeGenModule` | `lib/CodeGen/CodeGenModule.cpp:333` |
| `lib/CodeGen/CodeGenAction.cpp:1015` | `CodeGen::CoverageMappingModuleGen::setUpCoverageCallbacks` | `lib/CodeGen/CoverageMappingGen.cpp:60` |
| `lib/CodeGen/CodeGenAction.cpp:1030` | `MacroPPCallbacks::MacroPPCallbacks` | `lib/CodeGen/MacroPPCallbacks.cpp:61` |
| `lib/Driver/Driver.cpp:6354` | `AIX::AIX` | `lib/Driver/ToolChains/AIX.cpp:345` |
| `lib/Driver/Driver.cpp:6420` | `AMDGPUToolChain::AMDGPUToolChain` | `lib/Driver/ToolChains/AMDGPU.cpp:686` |
| `lib/Driver/Driver.cpp:892` | `AMDGPUOpenMPToolChain::AMDGPUOpenMPToolChain` | `lib/Driver/ToolChains/AMDGPUOpenMP.cpp:32` |
| `lib/Driver/Driver.cpp:6494` | `AVRToolChain::AVRToolChain` | `lib/Driver/ToolChains/AVR.cpp:366` |
| `lib/Driver/ToolChain.cpp:192` | `tools::aarch64::getAArch64TargetFeatures` | `lib/Driver/ToolChains/Arch/AArch64.cpp:189` |
| `lib/Driver/ToolChain.cpp:246` | `arm::getARMFloatABI` | `lib/Driver/ToolChains/Arch/ARM.cpp:443` |
| `lib/Driver/Driver.cpp:687` | `tools::riscv::getRISCVArch` | `lib/Driver/ToolChains/Arch/RISCV.cpp:276` |
| `lib/Driver/Driver.cpp:6519` | `toolchains::BareMetal::handlesTarget` | `lib/Driver/ToolChains/BareMetal.cpp:235` |
| `lib/Driver/Driver.cpp:6516` | `CSKYToolChain::CSKYToolChain` | `lib/Driver/ToolChains/CSKYToolChain.cpp:35` |
| `lib/Driver/Driver.cpp:5873` | `tools::getCXX20NamedModuleOutputPath` | `lib/Driver/ToolChains/Clang.cpp:3913` |
| `lib/Driver/ToolChain.cpp:193` | `tools::unifyTargetFeatures` | `lib/Driver/ToolChains/CommonArgs.cpp:377` |
| `lib/Driver/Driver.cpp:6436` | `CrossWindowsToolChain::CrossWindowsToolChain` | `lib/Driver/ToolChains/CrossWindows.cpp:212` |
| `lib/Driver/Driver.cpp:808` | `CudaToolChain::CudaToolChain` | `lib/Driver/ToolChains/Cuda.cpp:816` |
| `lib/Driver/Driver.cpp:2472` | `tools::darwin::getArchTypeForMachOArchName` | `lib/Driver/ToolChains/Darwin.cpp:42` |
| `lib/Driver/Driver.cpp:6369` | `DragonFly::DragonFly` | `lib/Driver/ToolChains/DragonFly.cpp:205` |
| `lib/Driver/ToolChain.cpp:468` | `Flang::Flang` | `lib/Driver/ToolChains/Flang.cpp:893` |
| `lib/Driver/Driver.cpp:6382` | `FreeBSD::FreeBSD` | `lib/Driver/ToolChains/FreeBSD.cpp:395` |
| `lib/Driver/Driver.cpp:6407` | `Fuchsia::Fuchsia` | `lib/Driver/ToolChains/Fuchsia.cpp:254` |
| `lib/Driver/Driver.cpp:6430` | `Generic_GCC::Generic_GCC` | `lib/Driver/ToolChains/Gnu.cpp:3054` |
| `lib/Driver/Driver.cpp:6551` | `HIPAMDToolChain::HIPAMDToolChain` | `lib/Driver/ToolChains/HIPAMD.cpp:251` |
| `lib/Driver/Driver.cpp:6556` | `HIPSPVToolChain::HIPSPVToolChain` | `lib/Driver/ToolChains/HIPSPV.cpp:123` |
| `lib/Driver/Driver.cpp:1328` | `toolchains::HLSLToolChain::parseTargetProfile` | `lib/Driver/ToolChains/HLSL.cpp:222` |
| `lib/Driver/Driver.cpp:6357` | Platform toolchain constructor selected on that line | `lib/Driver/ToolChains/`, file named after the selected class, line 165 |
| `lib/Driver/Driver.cpp:6387` | `HexagonToolChain::HexagonToolChain` | `lib/Driver/ToolChains/Hexagon.cpp:600` |
| `lib/Driver/Driver.cpp:6458` | `Hurd::Hurd` | `lib/Driver/ToolChains/Hurd.cpp:72` |
| `lib/Driver/Driver.cpp:6401` | `Linux::Linux` | `lib/Driver/ToolChains/Linux.cpp:219` |
| `lib/Driver/Driver.cpp:6498` | `MSP430ToolChain::MSP430ToolChain` | `lib/Driver/ToolChains/MSP430.cpp:109` |
| `lib/Driver/Driver.cpp:6447` | `MSVCToolChain::MSVCToolChain` | `lib/Driver/ToolChains/MSVC.cpp:427` |
| `lib/Driver/Driver.cpp:633` | `toolchains::MinGW::fixTripleArch` | `lib/Driver/ToolChains/MinGW.cpp:865` |
| `lib/Driver/Driver.cpp:6391` | `MipsLLVMToolChain::MipsLLVMToolChain` | `lib/Driver/ToolChains/MipsLinux.cpp:25` |
| `lib/Driver/Driver.cpp:6404` | `NaClToolChain::NaClToolChain` | `lib/Driver/ToolChains/NaCl.cpp:199` |
| `lib/Driver/Driver.cpp:6375` | `NetBSD::NetBSD` | `lib/Driver/ToolChains/NetBSD.cpp:382` |
| `lib/Driver/Driver.cpp:6399` | `OHOS::OHOS` | `lib/Driver/ToolChains/OHOS.cpp:131` |
| `lib/Driver/Driver.cpp:6372` | `OpenBSD::OpenBSD` | `lib/Driver/ToolChains/OpenBSD.cpp:316` |
| `lib/Driver/Driver.cpp:6394` | `PPCLinuxToolChain::PPCLinuxToolChain` | `lib/Driver/ToolChains/PPCLinux.cpp:46` |
| `lib/Driver/Driver.cpp:6452` | `PS4CPU::PS4CPU` | `lib/Driver/ToolChains/PS4CPU.cpp:506` |
| `lib/Driver/Driver.cpp:6502` | `toolchains::RISCVToolChain::hasGCCToolchain` | `lib/Driver/ToolChains/RISCVToolchain.cpp:38` |
| `lib/Driver/Driver.cpp:6410` | `Solaris::Solaris` | `lib/Driver/ToolChains/Solaris.cpp:309` |
| `lib/Driver/Driver.cpp:6477` | `TCELEToolChain::TCELEToolChain` | `lib/Driver/ToolChains/TCE.cpp:43` |
| `lib/Driver/Driver.cpp:6397` | `VEToolChain::VEToolChain` | `lib/Driver/ToolChains/VEToolchain.cpp:25` |
| `lib/Driver/Driver.cpp:6491` | `WebAssembly::WebAssembly` | `lib/Driver/ToolChains/WebAssembly.cpp:214` |
| `lib/Driver/Driver.cpp:6487` | `XCoreToolChain::XCoreToolChain` | `lib/Driver/ToolChains/XCore.cpp:88` |
| `lib/Driver/Driver.cpp:6464` | `ZOS::ZOS` | `lib/Driver/ToolChains/ZOS.cpp:26` |
| `lib/Driver/Driver.cpp:6075` | `types::appendSuffixForType` | `lib/Driver/Types.cpp:117` |
| `lib/Driver/ToolChain.cpp:312` | `XRayArgs::XRayArgs` | `lib/Driver/XRayArgs.cpp:27` |
| `lib/Frontend/FrontendActions.cpp:114` | `CreateASTDeclNodeLister` | `lib/Frontend/ASTConsumers.cpp:178` |
| `lib/Frontend/FrontendAction.cpp:969` | `createChainedIncludesSource` | `lib/Frontend/ChainedIncludesSource.cpp:90` |
| `lib/Frontend/CompilerInstance.cpp:499` | `AttachDependencyGraphGen` | `lib/Frontend/DependencyGraph.cpp:67` |
| `lib/Frontend/CompilerInvocation.cpp:3096` | `FrontendOptions::getInputKindForExtension` | `lib/Frontend/FrontendOptions.cpp:15` |
| `lib/Frontend/CompilerInstance.cpp:523` | `AttachHeaderIncludeGen` | `lib/Frontend/HeaderIncludeGen.cpp:138` |
| `lib/Frontend/CompilerInstance.cpp:471` | `InitializePreprocessor` | `lib/Frontend/InitPreprocessor.cpp:1526` |
| `lib/Frontend/FrontendAction.cpp:1049` | `LayoutOverrideSource::LayoutOverrideSource` | `lib/Frontend/LayoutOverrideSource.cpp:42` |
| `lib/Frontend/CompilerInstance.cpp:305` | `LogDiagnosticPrinter::LogDiagnosticPrinter` | `lib/Frontend/LogDiagnosticPrinter.cpp:20` |
| `lib/Frontend/FrontendActions.cpp:1084` | `DoPrintPreprocessedInput` | `lib/Frontend/PrintPreprocessedOutput.cpp:1077` |
| `lib/Frontend/CompilerInstance.cpp:353` | `SARIFDiagnosticPrinter::SARIFDiagnosticPrinter` | `lib/Frontend/SARIFDiagnosticPrinter.cpp:28` |
| `lib/Frontend/TextDiagnosticPrinter.cpp:39` | `TextDiagnostic::TextDiagnostic` | `lib/Frontend/TextDiagnostic.cpp:656` |
| `lib/Frontend/CompilerInstance.cpp:359` | `VerifyDiagnosticConsumer::VerifyDiagnosticConsumer` | `lib/Frontend/VerifyDiagnosticConsumer.cpp:669` |
| `lib/Interpreter/IncrementalParser.cpp:139` | `CreateFrontendAction` | `lib/FrontendTool/ExecuteCompilerInvocation.cpp:143` |
| `tools/libclang/CIndexUSRs.cpp:35` | `index::generateUSRForDecl` | `lib/Index/USRGeneration.cpp:1184` |
| `lib/Serialization/ASTReader.cpp:7852` | `ASTReader::ReadDeclRecord` | `lib/Serialization/ASTReaderDecl.cpp:3816` |
| `lib/Serialization/ASTReader.cpp:7917` | `ASTReader::ReadStmtFromStream` | `lib/Serialization/ASTReaderStmt.cpp:2869` |
| `lib/Frontend/ASTUnit.cpp:2358` | `ASTWriter::WriteAST` | `lib/Serialization/ASTWriter.cpp:4862` |
| `lib/Frontend/PrecompiledPreamble.cpp:309` | `PCHGenerator::HandleTranslationUnit` | `lib/Serialization/GeneratePCH.cpp:59` |
| `lib/Serialization/ASTReader.cpp:4358` | `GlobalModuleIndex::readIndex` | `lib/Serialization/GlobalModuleIndex.cpp:251` |

## Every S2 entry in the final explanation

Paths in this table start at `clang/`. For a class the declaration column locates the class itself. The definition column identifies its translation unit and one holding member body there. V and U count virtual and other used members in the saved fold. All incomplete counts were zero. For free functions the entry is the overload itself. Direct and total count followers, excluding the root, in the recorded first-reason graph. Owned is the subset of total that counts toward the 901 owned stayers. The graph records a witness for each propagated stay, so these counts do not predict how many would move after removing a root.

| S2 name | Declaration | Definition and member witness | V / U | Direct | Total | Owned |
| --- | --- | --- | --- | ---: | ---: | ---: |
| `clang::CStyleCastPtrExpr(clang::Sema &, clang::QualType, unsigned long)` | `lib/Interpreter/InterpreterUtils.h:41` | `lib/Interpreter/InterpreterUtils.cpp:34` | free | 0 | 0 | 0 |
| `clang::CreateAndPopulateDiagOpts(llvm::ArrayRef<const char *>)` | `include/clang/Frontend/CompilerInvocation.h:57` | `lib/Frontend/CompilerInvocation.cpp:2495` | free | 0 | 0 | 0 |
| `clang::IntegerLiteralExpr(clang::ASTContext &, unsigned long)` | `lib/Interpreter/InterpreterUtils.h:37` | `lib/Interpreter/InterpreterUtils.cpp:17` | free | 0 | 0 | 0 |
| `clang::createInvocation(llvm::ArrayRef<const char *>, clang::CreateInvocationOptions)` | `include/clang/Frontend/Utils.h:236` | `lib/Frontend/CreateInvocationFromCommandLine.cpp:30` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCXCursor(const clang::Attr *, const clang::Decl *, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:50` | `tools/libclang/CXCursor.cpp:132` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCXCursor(const clang::Decl *, CXTranslationUnitImpl *, clang::SourceRange, bool)` | `tools/libclang/CXCursor.h:52` | `tools/libclang/CXCursor.cpp:139` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCXCursor(const clang::Stmt *, const clang::Decl *, CXTranslationUnitImpl *, clang::SourceRange)` | `tools/libclang/CXCursor.h:55` | `tools/libclang/CXCursor.cpp:169` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCXCursorInvalid(CXCursorKind, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:58` | `tools/libclang/CXCursor.cpp:34` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorCXXBaseSpecifier(const clang::CXXBaseSpecifier *, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:130` | `tools/libclang/CXCursor.cpp:1030` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorLabelRef(clang::LabelStmt *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:207` | `tools/libclang/CXCursor.cpp:1111` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorMemberRef(const clang::FieldDecl *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:122` | `tools/libclang/CXCursor.cpp:1013` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorNamespaceRef(const clang::NamedDecl *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:106` | `tools/libclang/CXCursor.cpp:979` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorObjCClassRef(const clang::ObjCInterfaceDecl *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:79` | `tools/libclang/CXCursor.cpp:929` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorObjCProtocolRef(const clang::ObjCProtocolDecl *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:70` | `tools/libclang/CXCursor.cpp:913` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorObjCSuperClassRef(clang::ObjCInterfaceDecl *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:61` | `tools/libclang/CXCursor.cpp:897` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorOverloadedDeclRef(clang::TemplateName, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:223` | `tools/libclang/CXCursor.cpp:1148` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorOverloadedDeclRef(const clang::Decl *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:219` | `tools/libclang/CXCursor.cpp:1137` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorOverloadedDeclRef(const clang::OverloadExpr *, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:215` | `tools/libclang/CXCursor.cpp:1127` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorTemplateRef(const clang::TemplateDecl *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:96` | `tools/libclang/CXCursor.cpp:963` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorTypeRef(const clang::TypeDecl *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:88` | `tools/libclang/CXCursor.cpp:948` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeCursorVariableRef(const clang::VarDecl *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:114` | `tools/libclang/CXCursor.cpp:997` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeInclusionDirectiveCursor(clang::InclusionDirective *, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:199` | `tools/libclang/CXCursor.cpp:1100` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeMacroDefinitionCursor(const clang::MacroDefinitionRecord *, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:144` | `tools/libclang/CXCursor.cpp:1058` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeMacroExpansionCursor(clang::MacroDefinitionRecord *, clang::SourceLocation, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:156` | `tools/libclang/CXCursor.cpp:1075` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakeMacroExpansionCursor(clang::MacroExpansion *, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:152` | `tools/libclang/CXCursor.cpp:1069` | free | 0 | 0 | 0 |
| `clang::cxcursor::MakePreprocessingDirectiveCursor(clang::SourceRange, CXTranslationUnitImpl *)` | `tools/libclang/CXCursor.h:137` | `tools/libclang/CXCursor.cpp:1041` | free | 0 | 0 | 0 |
| `clang::cxcursor::createOverridenCXCursorsPool()` | `tools/libclang/CXCursor.h:251` | `tools/libclang/CXCursor.cpp:1657` | free | 0 | 0 | 0 |
| `clang::cxcursor::disposeOverridenCXCursorsPool(void *)` | `tools/libclang/CXCursor.h:254` | `tools/libclang/CXCursor.cpp:1661` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorASTUnit(CXCursor)` | `tools/libclang/CXCursor.h:243` | `tools/libclang/CXCursor.cpp:1192` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorAttr(CXCursor)` | `tools/libclang/CXCursor.h:240` | `tools/libclang/CXCursor.cpp:1184` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorCXXBaseSpecifier(CXCursor)` | `tools/libclang/CXCursor.h:134` | `tools/libclang/CXCursor.cpp:1036` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorContext(CXCursor)` | `tools/libclang/CXCursor.h:242` | `tools/libclang/CXCursor.cpp:1188` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorDecl(CXCursor)` | `tools/libclang/CXCursor.h:237` | `tools/libclang/CXCursor.cpp:1167` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorExpr(CXCursor)` | `tools/libclang/CXCursor.h:238` | `tools/libclang/CXCursor.cpp:1171` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorInclusionDirective(CXCursor)` | `tools/libclang/CXCursor.h:204` | `tools/libclang/CXCursor.cpp:1106` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorLabelRef(CXCursor)` | `tools/libclang/CXCursor.h:212` | `tools/libclang/CXCursor.cpp:1121` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorMacroDefinition(CXCursor)` | `tools/libclang/CXCursor.h:149` | `tools/libclang/CXCursor.cpp:1064` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorMemberRef(CXCursor)` | `tools/libclang/CXCursor.h:127` | `tools/libclang/CXCursor.cpp:1024` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorNamespaceRef(CXCursor)` | `tools/libclang/CXCursor.h:111` | `tools/libclang/CXCursor.cpp:991` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorObjCClassRef(CXCursor)` | `tools/libclang/CXCursor.h:85` | `tools/libclang/CXCursor.cpp:942` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorObjCProtocolRef(CXCursor)` | `tools/libclang/CXCursor.h:76` | `tools/libclang/CXCursor.cpp:923` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorObjCSuperClassRef(CXCursor)` | `tools/libclang/CXCursor.h:67` | `tools/libclang/CXCursor.cpp:907` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorOverloadedDeclRef(CXCursor)` | `tools/libclang/CXCursor.h:235` | `tools/libclang/CXCursor.cpp:1160` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorPreprocessingDirective(CXCursor)` | `tools/libclang/CXCursor.h:141` | `tools/libclang/CXCursor.cpp:1050` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorStmt(CXCursor)` | `tools/libclang/CXCursor.h:239` | `tools/libclang/CXCursor.cpp:1175` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorTU(CXCursor)` | `tools/libclang/CXCursor.h:244` | `tools/libclang/CXCursor.cpp:1199` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorTemplateRef(CXCursor)` | `tools/libclang/CXCursor.h:102` | `tools/libclang/CXCursor.cpp:973` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorTypeRef(CXCursor)` | `tools/libclang/CXCursor.h:93` | `tools/libclang/CXCursor.cpp:957` | free | 0 | 0 | 0 |
| `clang::cxcursor::getCursorVariableRef(CXCursor)` | `tools/libclang/CXCursor.h:119` | `tools/libclang/CXCursor.cpp:1007` | free | 0 | 0 | 0 |
| `clang::cxcursor::getDeclCursorUSR(const clang::Decl *, llvm::SmallVectorImpl<char> &)` | `tools/libclang/CXCursor.h:280` | `tools/libclang/CIndexUSRs.cpp:34` | free | 0 | 0 | 0 |
| `clang::cxcursor::getSelectorIdentifierCursor(int, CXCursor)` | `tools/libclang/CXCursor.h:266` | `tools/libclang/CXCursor.cpp:1239` | free | 0 | 0 | 0 |
| `clang::cxcursor::getSelectorIdentifierIndexAndLoc(CXCursor)` | `tools/libclang/CXCursor.h:258` | `tools/libclang/CXCursor.cpp:1222` | free | 0 | 0 | 0 |
| `clang::cxcursor::isFirstInDeclGroup(CXCursor)` | `tools/libclang/CXCursor.h:288` | `tools/libclang/CXCursor.cpp:1310` | free | 0 | 0 | 0 |
| `clang::cxcursor::operator==(CXCursor, CXCursor)` | `tools/libclang/CXCursor.h:282` | `tools/libclang/CXCursor.cpp:1303` | free | 0 | 0 | 0 |
| `clang::cxstring::createDup(llvm::StringRef)` | `tools/libclang/CXString.h:59` | `tools/libclang/CXString.cpp:105` | free | 0 | 0 | 0 |
| `clang::cxstring::createEmpty()` | `tools/libclang/CXString.h:30` | `tools/libclang/CXString.cpp:43` | free | 0 | 0 | 0 |
| `clang::cxstring::createNull()` | `tools/libclang/CXString.h:35` | `tools/libclang/CXString.cpp:50` | free | 0 | 0 | 0 |
| `clang::cxstring::createRef(const char *)` | `tools/libclang/CXString.h:41` | `tools/libclang/CXString.cpp:57` | free | 0 | 0 | 0 |
| `clang::cxstring::createRef(llvm::StringRef)` | `tools/libclang/CXString.h:53` | `tools/libclang/CXString.cpp:80` | free | 0 | 0 | 0 |
| `clang::cxstring::createSet(const std::vector<std::basic_string<char>> &)` | `tools/libclang/CXString.h:70` | `tools/libclang/CXString.cpp:122` | free | 0 | 0 | 0 |
| `clang::cxtype::MakeCXType(clang::QualType, CXTranslationUnitImpl *)` | `tools/libclang/CXType.h:22` | `tools/libclang/CXType.cpp:129` | free | 0 | 0 | 0 |
| `clang::driver::getDriverOptTable()` | `include/clang/Driver/Options.h:53` | `lib/Driver/DriverOptions.cpp:52` | free | 0 | 0 | 0 |
| `clang::getLastArgIntValue(const llvm::opt::ArgList &, llvm::opt::OptSpecifier, int, clang::DiagnosticsEngine *, unsigned int)` | `include/clang/Driver/OptionUtils.h:33` | `lib/Driver/OptionUtils.cpp:36` | free | 0 | 0 | 0 |
| `clang::getLastArgUInt64Value(const llvm::opt::ArgList &, llvm::opt::OptSpecifier, unsigned long, clang::DiagnosticsEngine *, unsigned int)` | `include/clang/Driver/OptionUtils.h:43` | `lib/Driver/OptionUtils.cpp:41` | free | 0 | 0 | 0 |
| `clang::index::createIndexingASTConsumer(std::shared_ptr<clang::index::IndexDataConsumer>, const clang::index::IndexingOptions &, std::shared_ptr<clang::Preprocessor>, std::function<bool (const clang::Decl *)>)` | `include/clang/Index/IndexingAction.h:41` | `lib/Index/IndexingAction.cpp:171` | free | 0 | 0 | 0 |
| `clang::index::getSymbolInfo(const clang::Decl *)` | `include/clang/Index/IndexSymbol.h:151` | `lib/Index/IndexSymbol.cpp:86` | free | 0 | 0 | 0 |
| `clang::index::indexASTUnit(clang::ASTUnit &, clang::index::IndexDataConsumer &, clang::index::IndexingOptions)` | `include/clang/Index/IndexingAction.h:54` | `lib/Index/IndexingAction.cpp:260` | free | 0 | 0 | 0 |
| `clang::serialized_diags::SDErrorCategory()` | `include/clang/Frontend/SerializedDiagnosticReader.h:39` | `lib/Frontend/SerializedDiagnosticReader.cpp:369` | free | 0 | 0 | 0 |
| `clang::CIndexer` | `tools/libclang/CIndexer.h:34` | `tools/libclang/CIndexer.cpp:100` `CIndexer::getClangResourcesPath` | 0 / 1 | 0 | 0 | 0 |
| `clang::PCHContainerOperations` | `include/clang/Serialization/PCHContainerOperations.h:87` | `lib/Serialization/PCHContainerOperations.cpp:68` `PCHContainerOperations::PCHContainerOperations` | 0 / 1 | 0 | 0 | 0 |
| `clang::ReplCodeCompleter` | `include/clang/Interpreter/CodeCompletion.h:26` | `lib/Interpreter/CodeCompletion.cpp:355` `ReplCodeCompleter::codeComplete` | 0 / 1 | 0 | 0 | 0 |
| `clang::cxstring::CXStringPool` | `tools/libclang/CXString.h:73` | `tools/libclang/CXString.cpp:136` `CXStringPool::~CXStringPool` | 0 / 1 | 1 | 1 | 1 |
| `clang::driver::Compilation` | `include/clang/Driver/Compilation.h:45` | `lib/Driver/Compilation.cpp:45` `Compilation::~Compilation` | 0 / 1 | 0 | 0 | 0 |
| `clang::driver::JobList` | `include/clang/Driver/Job.h:262` | `lib/Driver/Job.cpp:453` `JobList::Print` | 0 / 1 | 0 | 0 | 0 |
| `clang::index::CommentToXMLConverter` | `include/clang/Index/CommentToXML.h:23` | `lib/Index/CommentToXML.cpp:1145` `CommentToXMLConverter::~CommentToXMLConverter` | 0 / 1 | 0 | 0 | 0 |
| `clang::serialization::DeclarationNameKey` | `include/clang/Serialization/ASTBitCodes.h:2070` | `lib/Serialization/ASTReader.cpp:1178` `DeclarationNameKey::getHash` | 0 / 1 | 1 | 1 | 1 |
| `clang::serialized_diags::SerializedDiagnosticReader` | `include/clang/Frontend/SerializedDiagnosticReader.h:60` | `lib/Frontend/SerializedDiagnosticReader.cpp:28` `SerializedDiagnosticReader::readDiagnostics` | 0 / 1 | 0 | 0 | 0 |
| `clang::LibclangInvocationReporter` | `tools/libclang/CIndexer.h:102` | `tools/libclang/CIndexer.cpp:170` `LibclangInvocationReporter::LibclangInvocationReporter` | 0 / 2 | 0 | 0 | 0 |
| `clang::ASTUnit` | `include/clang/Frontend/ASTUnit.h:89` | `lib/Frontend/ASTUnit.cpp:2179` `ASTUnit::CodeComplete` | 0 / 27 | 1 | 1 | 1 |
| `clang::CompilerInvocation` | `include/clang/Frontend/CompilerInvocation.h:211` | `lib/Frontend/CompilerInvocation.cpp:4895` `CompilerInvocation::CreateFromArgs` | 0 / 3 | 0 | 0 | 0 |
| `clang::CompilerInvocationBase` | `include/clang/Frontend/CompilerInvocation.h:74` | `lib/Frontend/CompilerInvocation.cpp:155` `CompilerInvocationBase::deep_copy_assign` | 0 / 3 | 3 | 4 | 4 |
| `clang::cxcursor::MacroExpansionCursor` | `tools/libclang/CXCursor.h:166` | `tools/libclang/CXCursor.cpp:1089` `MacroExpansionCursor::getDefinition` | 0 / 3 | 0 | 0 | 0 |
| `clang::driver::Driver` | `include/clang/Driver/Driver.h:77` | `lib/Driver/Driver.cpp:1204` `Driver::BuildCompilation` | 0 / 3 | 0 | 0 | 0 |
| `clang::Value` | `include/clang/Interpreter/Value.h:93` | `lib/Interpreter/Value.cpp:123` `Value::Value` | 0 / 7 | 2 | 2 | 0 |
| `clang::ASTDeclListAction` | `include/clang/Frontend/FrontendActions.h:74` | `lib/Frontend/FrontendActions.cpp:113` `ASTDeclListAction::CreateASTConsumer` | 1 / 0 | 0 | 0 | 0 |
| `clang::ASTDeserializationListener` | `include/clang/Serialization/ASTDeserializationListener.h:30` | `lib/Serialization/ASTCommon.cpp:23` `ASTDeserializationListener::~ASTDeserializationListener` | 1 / 0 | 0 | 0 | 0 |
| `clang::ASTDumpAction` | `include/clang/Frontend/FrontendActions.h:68` | `lib/Frontend/FrontendActions.cpp:104` `ASTDumpAction::CreateASTConsumer` | 1 / 0 | 0 | 0 | 0 |
| `clang::ASTFrontendAction` | `include/clang/Frontend/FrontendAction.h:243` | `lib/Frontend/FrontendAction.cpp:1169` `ASTFrontendAction::ExecuteAction` | 1 / 0 | 0 | 0 | 0 |
| `clang::ASTPrintAction` | `include/clang/Frontend/FrontendActions.h:62` | `lib/Frontend/FrontendActions.cpp:96` `ASTPrintAction::CreateASTConsumer` | 1 / 0 | 0 | 0 | 0 |
| `clang::ASTViewAction` | `include/clang/Frontend/FrontendActions.h:80` | `lib/Frontend/FrontendActions.cpp:118` `ASTViewAction::CreateASTConsumer` | 1 / 0 | 0 | 0 | 0 |
| `clang::CodeGenerator` | `include/clang/CodeGen/ModuleBuilder.h:52` | `lib/CodeGen/ModuleBuilder.cpp:326` `CodeGenerator::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::DumpCompilerOptionsAction` | `include/clang/Frontend/FrontendActions.h:46` | `lib/Frontend/FrontendActions.cpp:1123` `DumpCompilerOptionsAction::ExecuteAction` | 1 / 0 | 0 | 0 | 0 |
| `clang::DumpRawTokensAction` | `include/clang/Frontend/FrontendActions.h:300` | `lib/Frontend/FrontendActions.cpp:976` `DumpRawTokensAction::ExecuteAction` | 1 / 0 | 0 | 0 | 0 |
| `clang::DumpTokensAction` | `include/clang/Frontend/FrontendActions.h:305` | `lib/Frontend/FrontendActions.cpp:994` `DumpTokensAction::ExecuteAction` | 1 / 0 | 0 | 0 | 0 |
| `clang::EmitAssemblyAction` | `include/clang/CodeGen/CodeGenAction.h:91` | `lib/CodeGen/CodeGenAction.cpp:1232` `EmitAssemblyAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::EmitBCAction` | `include/clang/CodeGen/CodeGenAction.h:97` | `lib/CodeGen/CodeGenAction.cpp:1236` `EmitBCAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::EmitCodeGenOnlyAction` | `include/clang/CodeGen/CodeGenAction.h:115` | `lib/CodeGen/CodeGenAction.cpp:1248` `EmitCodeGenOnlyAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::EmitLLVMAction` | `include/clang/CodeGen/CodeGenAction.h:103` | `lib/CodeGen/CodeGenAction.cpp:1240` `EmitLLVMAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::EmitLLVMOnlyAction` | `include/clang/CodeGen/CodeGenAction.h:109` | `lib/CodeGen/CodeGenAction.cpp:1244` `EmitLLVMOnlyAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::EmitObjAction` | `include/clang/CodeGen/CodeGenAction.h:121` | `lib/CodeGen/CodeGenAction.cpp:1252` `EmitObjAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::GenerateInterfaceStubsAction` | `include/clang/Frontend/FrontendActions.h:136` | `lib/Frontend/InterfaceStubFunctionsConsumer.cpp:338` `GenerateInterfaceStubsAction::CreateASTConsumer` | 1 / 0 | 0 | 0 | 0 |
| `clang::GenerateReducedModuleInterfaceAction` | `include/clang/Frontend/FrontendActions.h:171` | `lib/Frontend/FrontendActions.cpp:298` `GenerateReducedModuleInterfaceAction::CreateASTConsumer` | 1 / 0 | 0 | 0 | 0 |
| `clang::GetDependenciesByModuleNameAction` | `include/clang/Frontend/FrontendActions.h:322` | `lib/Frontend/FrontendActions.cpp:1202` `GetDependenciesByModuleNameAction::ExecuteAction` | 1 / 0 | 0 | 0 | 0 |
| `clang::ModuleFileExtensionReader` | `include/clang/Serialization/ModuleFileExtension.h:138` | `lib/Serialization/ModuleFileExtension.cpp:20` `ModuleFileExtensionReader::~ModuleFileExtensionReader` | 1 / 0 | 0 | 0 | 0 |
| `clang::ModuleFileExtensionWriter` | `include/clang/Serialization/ModuleFileExtension.h:111` | `lib/Serialization/ModuleFileExtension.cpp:18` `ModuleFileExtensionWriter::~ModuleFileExtensionWriter` | 1 / 0 | 0 | 0 | 0 |
| `clang::ObjectFilePCHContainerWriter` | `include/clang/CodeGen/ObjectFilePCHContainerOperations.h:18` | `lib/CodeGen/ObjectFilePCHContainerOperations.cpp:346` `ObjectFilePCHContainerWriter::CreatePCHContainerGenerator` | 1 / 0 | 0 | 0 | 0 |
| `clang::PluginASTAction` | `include/clang/Frontend/FrontendAction.h:257` | `lib/Frontend/FrontendAction.cpp:1196` `PluginASTAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::PreprocessOnlyAction` | `include/clang/Frontend/FrontendActions.h:310` | `lib/Frontend/FrontendActions.cpp:1006` `PreprocessOnlyAction::ExecuteAction` | 1 / 0 | 0 | 0 | 0 |
| `clang::PreprocessorFrontendAction` | `include/clang/Frontend/FrontendAction.h:288` | `lib/Frontend/FrontendAction.cpp:1199` `PreprocessorFrontendAction::CreateASTConsumer` | 1 / 0 | 0 | 0 | 0 |
| `clang::PrintDependencyDirectivesSourceMinimizerAction` | `include/clang/Frontend/FrontendActions.h:285` | `lib/Frontend/FrontendActions.cpp:1171` `PrintDependencyDirectivesSourceMinimizerAction::ExecuteAction` | 1 / 0 | 0 | 0 | 0 |
| `clang::PrintPreambleAction` | `include/clang/Frontend/FrontendActions.h:274` | `lib/Frontend/FrontendActions.cpp:1088` `PrintPreambleAction::ExecuteAction` | 1 / 0 | 0 | 0 | 0 |
| `clang::PrintPreprocessedAction` | `include/clang/Frontend/FrontendActions.h:315` | `lib/Frontend/FrontendActions.cpp:1020` `PrintPreprocessedAction::ExecuteAction` | 1 / 0 | 0 | 0 | 0 |
| `clang::RawPCHContainerWriter` | `include/clang/Serialization/PCHContainerOperations.h:66` | `lib/Serialization/PCHContainerOperations.cpp:51` `RawPCHContainerWriter::CreatePCHContainerGenerator` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::AnalyzeJobAction` | `include/clang/Driver/Action.h:451` | `lib/Driver/Action.cpp:365` `AnalyzeJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::AssembleJobAction` | `include/clang/Driver/Action.h:495` | `lib/Driver/Action.cpp:385` `AssembleJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::BackendJobAction` | `include/clang/Driver/Action.h:484` | `lib/Driver/Action.cpp:380` `BackendJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::BinaryAnalyzeJobAction` | `include/clang/Driver/Action.h:678` | `lib/Driver/Action.cpp:457` `BinaryAnalyzeJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::BindArchAction` | `include/clang/Driver/Action.h:248` | `lib/Driver/Action.cpp:179` `BindArchAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::CompileJobAction` | `include/clang/Driver/Action.h:473` | `lib/Driver/Action.cpp:375` `CompileJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::DsymutilJobAction` | `include/clang/Driver/Action.h:539` | `lib/Driver/Action.cpp:405` `DsymutilJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::ExtractAPIJobAction` | `include/clang/Driver/Action.h:438` | `lib/Driver/Action.cpp:360` `ExtractAPIJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::IfsMergeJobAction` | `include/clang/Driver/Action.h:506` | `lib/Driver/Action.cpp:390` `IfsMergeJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::InputAction` | `include/clang/Driver/Action.h:229` | `lib/Driver/Action.cpp:174` `InputAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::JobAction` | `include/clang/Driver/Action.h:399` | `lib/Driver/Action.cpp:336` `JobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::LinkJobAction` | `include/clang/Driver/Action.h:517` | `lib/Driver/Action.cpp:395` `LinkJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::LinkerWrapperJobAction` | `include/clang/Driver/Action.h:656` | `lib/Driver/Action.cpp:446` `LinkerWrapperJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::LipoJobAction` | `include/clang/Driver/Action.h:528` | `lib/Driver/Action.cpp:400` `LipoJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::MigrateJobAction` | `include/clang/Driver/Action.h:462` | `lib/Driver/Action.cpp:370` `MigrateJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::OffloadAction` | `include/clang/Driver/Action.h:268` | `lib/Driver/Action.cpp:184` `OffloadAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::OffloadBundlingJobAction` | `include/clang/Driver/Action.h:584` | `lib/Driver/Action.cpp:430` `OffloadBundlingJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::OffloadPackagerJobAction` | `include/clang/Driver/Action.h:645` | `lib/Driver/Action.cpp:440` `OffloadPackagerJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::OffloadUnbundlingJobAction` | `include/clang/Driver/Action.h:596` | `lib/Driver/Action.cpp:435` `OffloadUnbundlingJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::PrecompileJobAction` | `include/clang/Driver/Action.h:424` | `lib/Driver/Action.cpp:349` `PrecompileJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::PreprocessJobAction` | `include/clang/Driver/Action.h:413` | `lib/Driver/Action.cpp:344` `PreprocessJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::StaticLibJobAction` | `include/clang/Driver/Action.h:667` | `lib/Driver/Action.cpp:452` `StaticLibJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::VerifyDebugInfoJobAction` | `include/clang/Driver/Action.h:562` | `lib/Driver/Action.cpp:419` `VerifyDebugInfoJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::VerifyJobAction` | `include/clang/Driver/Action.h:550` | `lib/Driver/Action.cpp:410` `VerifyJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::driver::VerifyPCHJobAction` | `include/clang/Driver/Action.h:573` | `lib/Driver/Action.cpp:425` `VerifyPCHJobAction::anchor` | 1 / 0 | 0 | 0 | 0 |
| `clang::TextDiagnosticBuffer` | `include/clang/Frontend/TextDiagnosticBuffer.h:25` | `lib/Frontend/TextDiagnosticBuffer.cpp:23` `TextDiagnosticBuffer::HandleDiagnostic` | 1 / 1 | 0 | 0 | 0 |
| `clang::driver::Action` | `include/clang/Driver/Action.h:47` | `lib/Driver/Action.cpp:18` `Action::~Action` | 1 / 1 | 0 | 0 | 0 |
| `clang::DiagnosticRenderer` | `include/clang/Frontend/DiagnosticRenderer.h:47` | `lib/Frontend/DiagnosticRenderer.cpp:36` `DiagnosticRenderer::~DiagnosticRenderer` | 1 / 2 | 0 | 0 | 0 |
| `clang::ASTMergeAction` | `include/clang/Frontend/FrontendActions.h:246` | `lib/Frontend/ASTMerge.cpp:24` `ASTMergeAction::BeginSourceFileAction` | 10 / 0 | 0 | 0 | 0 |
| `clang::WrapperFrontendAction` | `include/clang/Frontend/FrontendAction.h:305` | `lib/Frontend/FrontendAction.cpp:1212` `WrapperFrontendAction::BeginInvocation` | 14 / 0 | 0 | 0 | 0 |
| `clang::BuildPreambleErrorCategory` | `include/clang/Frontend/PrecompiledPreamble.h:250` | `lib/Frontend/PrecompiledPreamble.cpp:844` `BuildPreambleErrorCategory::message` | 2 / 0 | 0 | 0 | 0 |
| `clang::GenerateHeaderUnitAction` | `include/clang/Frontend/FrontendActions.h:178` | `lib/Frontend/FrontendActions.cpp:305` `GenerateHeaderUnitAction::BeginSourceFileAction` | 2 / 0 | 0 | 0 | 0 |
| `clang::GenerateModuleAction` | `include/clang/Frontend/FrontendActions.h:116` | `lib/Frontend/FrontendActions.cpp:217` `GenerateModuleAction::CreateASTConsumer` | 2 / 0 | 0 | 0 | 0 |
| `clang::GenerateModuleFromModuleMapAction` | `include/clang/Frontend/FrontendActions.h:147` | `lib/Frontend/FrontendActions.cpp:232` `GenerateModuleFromModuleMapAction::BeginSourceFileAction` | 2 / 0 | 0 | 0 | 0 |
| `clang::InitOnlyAction` | `include/clang/Frontend/FrontendActions.h:23` | `lib/Frontend/FrontendActions.cpp:63` `InitOnlyAction::CreateASTConsumer` | 2 / 0 | 0 | 0 | 0 |
| `clang::ModuleFileExtension` | `include/clang/Serialization/ModuleFileExtension.h:65` | `lib/Serialization/ModuleFileExtension.cpp:16` `ModuleFileExtension::hashExtension` | 2 / 0 | 0 | 0 | 0 |
| `clang::ObjectFilePCHContainerReader` | `include/clang/CodeGen/ObjectFilePCHContainerOperations.h:34` | `lib/CodeGen/ObjectFilePCHContainerOperations.cpp:361` `ObjectFilePCHContainerReader::ExtractPCH` | 2 / 0 | 0 | 0 | 0 |
| `clang::RawPCHContainerReader` | `include/clang/Serialization/PCHContainerOperations.h:80` | `lib/Serialization/PCHContainerOperations.cpp:64` `RawPCHContainerReader::ExtractPCH` | 2 / 0 | 0 | 0 | 0 |
| `clang::ReadPCHAndPreprocessAction` | `include/clang/Frontend/FrontendActions.h:36` | `lib/Frontend/FrontendActions.cpp:86` `ReadPCHAndPreprocessAction::CreateASTConsumer` | 2 / 0 | 0 | 0 | 0 |
| `clang::SyntaxOnlyAction` | `include/clang/Frontend/FrontendActions.h:187` | `lib/Frontend/FrontendActions.cpp:324` `SyntaxOnlyAction::CreateASTConsumer` | 2 / 0 | 0 | 0 | 0 |
| `clang::TemplightDumpAction` | `include/clang/Frontend/FrontendActions.h:230` | `lib/Frontend/FrontendActions.cpp:579` `TemplightDumpAction::CreateASTConsumer` | 2 / 0 | 0 | 0 | 0 |
| `clang::VerifyPCHAction` | `include/clang/Frontend/FrontendActions.h:219` | `lib/Frontend/FrontendActions.cpp:335` `VerifyPCHAction::CreateASTConsumer` | 2 / 0 | 0 | 0 | 0 |
| `clang::driver::Tool` | `include/clang/Driver/Tool.h:32` | `lib/Driver/Tool.cpp:20` `Tool::ConstructJobMultipleOutputs` | 2 / 0 | 0 | 0 | 0 |
| `clang::IncrementalCUDADeviceParser` | `lib/Interpreter/DeviceOffload.h:22` | `lib/Interpreter/DeviceOffload.cpp:45` `IncrementalCUDADeviceParser::Parse` | 2 / 1 | 0 | 0 | 0 |
| `clang::IncrementalParser` | `lib/Interpreter/IncrementalParser.h:40` | `lib/Interpreter/IncrementalParser.cpp:306` `IncrementalParser::Parse` | 2 / 4 | 2 | 672 | 642 |
| `clang::MultiplexConsumer` | `include/clang/Frontend/MultiplexConsumer.h:51` | `lib/Frontend/MultiplexConsumer.cpp:365` `MultiplexConsumer::AssignInheritanceModel` | 22 / 1 | 0 | 0 | 0 |
| `clang::DependencyFileGenerator` | `include/clang/Frontend/Utils.h:104` | `lib/Frontend/DependencyFile.cpp:233` `DependencyFileGenerator::attachToPreprocessor` | 3 / 0 | 0 | 0 | 0 |
| `clang::DumpModuleInfoAction` | `include/clang/Frontend/FrontendActions.h:199` | `lib/Frontend/FrontendActions.cpp:812` `DumpModuleInfoAction::BeginInvocation` | 3 / 0 | 0 | 0 | 0 |
| `clang::GenerateModuleInterfaceAction` | `include/clang/Frontend/FrontendActions.h:157` | `lib/Frontend/FrontendActions.cpp:265` `GenerateModuleInterfaceAction::BeginSourceFileAction` | 3 / 0 | 0 | 0 | 0 |
| `clang::GeneratePCHAction` | `include/clang/Frontend/FrontendActions.h:86` | `lib/Frontend/FrontendActions.cpp:182` `GeneratePCHAction::BeginSourceFileAction` | 3 / 0 | 0 | 0 | 0 |
| `clang::driver::CC1Command` | `include/clang/Driver/Job.h:243` | `lib/Driver/Job.cpp:410` `CC1Command::Execute` | 3 / 0 | 0 | 0 | 0 |
| `clang::driver::Command` | `include/clang/Driver/Job.h:106` | `lib/Driver/Job.cpp:326` `Command::Execute` | 3 / 0 | 0 | 0 | 0 |
| `clang::FrontendAction` | `include/clang/Frontend/FrontendAction.h:36` | `lib/Frontend/FrontendAction.cpp:1100` `FrontendAction::EndSourceFile` | 3 / 1 | 0 | 0 | 0 |
| `clang::DiagnosticNoteRenderer` | `include/clang/Frontend/DiagnosticRenderer.h:142` | `lib/Frontend/DiagnosticRenderer.cpp:620` `DiagnosticNoteRenderer::emitBuildingModuleLocation` | 4 / 0 | 0 | 0 | 0 |
| `clang::ModuleDependencyCollector` | `include/clang/Frontend/Utils.h:136` | `lib/Frontend/ModuleDependencyCollector.cpp:179` `ModuleDependencyCollector::addFile` | 4 / 0 | 0 | 0 | 0 |
| `clang::TextDiagnosticPrinter` | `include/clang/Frontend/TextDiagnosticPrinter.h:27` | `lib/Frontend/TextDiagnosticPrinter.cpp:36` `TextDiagnosticPrinter::BeginSourceFile` | 4 / 0 | 0 | 0 | 0 |
| `clang::driver::ToolChain` | `include/clang/Driver/ToolChain.h:92` | `lib/Driver/ToolChain.cpp:1314` `ToolChain::AddCCKextLibArgs` | 48 / 0 | 1 | 1 | 1 |
| `clang::DependencyCollector` | `include/clang/Frontend/Utils.h:63` | `lib/Frontend/DependencyFile.cpp:214` `DependencyCollector::attachToASTReader` | 5 / 0 | 0 | 0 | 0 |
| `clang::IncrementalExecutor` | `lib/Interpreter/IncrementalExecutor.h:38` | `lib/Interpreter/IncrementalExecutor.cpp:73` `IncrementalExecutor::addModule` | 5 / 3 | 0 | 0 | 0 |
| `clang::CodeGenAction` | `include/clang/CodeGen/CodeGenAction.h:24` | `lib/CodeGen/CodeGenAction.cpp:972` `CodeGenAction::BeginSourceFileAction` | 6 / 0 | 1 | 1 | 1 |
| `clang::PreambleCallbacks` | `include/clang/Frontend/PrecompiledPreamble.h:211` | `lib/Frontend/PrecompiledPreamble.cpp:826` `PreambleCallbacks::AfterExecute` | 6 / 0 | 0 | 0 | 0 |
| `clang::CompilerInstance` | `include/clang/Frontend/CompilerInstance.h:79` | `lib/Frontend/CompilerInstance.cpp:2204` `CompilerInstance::createModuleFromSource` | 6 / 7 | 0 | 0 | 0 |
| `clang::MultiplexASTDeserializationListener` | `include/clang/Frontend/MultiplexConsumer.h:29` | `lib/Frontend/MultiplexConsumer.cpp:55` `MultiplexASTDeserializationListener::DeclRead` | 9 / 0 | 0 | 0 | 0 |
