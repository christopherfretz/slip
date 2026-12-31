# Lex turn 5 — saved image and the Module rename

The judged image put `SourceLocation` in `clang` and both free comparison
operators in `llvm`. It also left an unqualified macro return type and
two using directives pointing at names outside their new scopes. These
are observations from the **turn 5 image before the rename**. No migration
was rerun.

## Separate rename after turn 5

All 103 binding conflicts had the same message,
`the name of clang::Module is bound to llvm::Module`. Slip
`095dd0be75c23b0cac1c6fffdd5dc0aced8fdb72` with Kiln
`81c9d17ead5e353773b2c8ccfa14ce7b51549afc` accepted
`rename clang::Module Module_clang class` on the auxiliary replay.
The closed-world plan had the same 356 units and 914 owned paths.
Slip checked that the new name was free in `llvm`.

- Exit 0, `verified_by_outcome`, **696 places in 51 files**, zero
  written unjudged. No refusal. Of 356 readers, 95 were unchanged
  and 261 were decided by the fresh-name rule.
- Slip left seven uncompiled places. Five were classified as `other`
  at `APINotesYAMLCompiler.cpp:619` and `ModuleMap.cpp:480,481,482,485`.
  Two were `dropped_argument` at `ModuleMap.cpp:946` and
  `SemaModule.cpp:793`. It separately counted 58 mentions.
- The transferred diff matched the replay byte for byte. Replacing
  the new identifier with the old one recovered every edited input.
  All 914 owned files matched the auxiliary image after transfer.
  The single local stand-in commit is `54ea81407eb648e757527700342847cd55240b1e`.
  The fifth rename check is in the next steps file. Whether this
  clears the binding conflicts awaits a later judgment.

## Four openings the planner could not write

The [four complete list items](opening-items.json) retain all fields,
including the proposed workarounds, with source paths made relative.
Each is an open order-one spelling gap against the image, with zero
readers, no omitted entities and no spelling tried. No proposed stay
was applied. The [member table](opening-members.tsv) gives each listed
subject, the other stayers at the opening, and the remaining members
of the mixed includes discussed below. Filter `listed_subject` to
`yes` for the 484 named occurrences.

| Item | Opening in clang/include/clang/AST | Reason | Listed subjects | New pins |
|---|---|---|---:|---:|
| `39228f190d389f64` | ASTFwd.h:17:11 | `stay_not_honoured` | 473 | 473 in map 1 |
| `e07563c0069c1837` | Attr.h:35:11 | `stay_not_honoured` | 1 | 1 in map 2 |
| `8a34e752c1d75e5e` | Type.h:111:11 | `stay_not_honoured` | 8 | 7 in map 1 |
| `c9cb11e27f7b92bf` | Type.h:1678:11 | `unkeyed_unit` | 2 | 2 in map 1 |

The list names movers held back because another opening of the same
declaration would have moved. The trace records `whole_opening` for
all 483 distinct keys. All have final stay reason `S6 pin`.
`TypedefNameDecl` belongs to two items. The first map also kept
`IdentifierTable` through its tie to `IdentifierInfo`. This accounts
for the fall from 5,177 provisional movers to 4,693.

The first three openings mix declarations that have to stay with
ones the planner would move. The planner cannot preserve the stayers
by wrapping the available spans. The list does not single out one
offending declaration for each such refusal. The following details
come from the member records, the opening trace and the final stay
explanations. A generated include can stand for many declarations.

- **ASTFwd.h:17.** The 473 listed classes consist of 18 from
  `DeclNodes.inc` at line 21, 37 from `StmtNodes.inc` at 24, 413
  from `AttrList.inc` at 35 and five explicit declarations,
  `CXXCtorInitializer`, `OMPClause`, `Attr`, `ObjCProtocolLoc` and
  `ConceptReference`. At line 21 the other 95 member rows already
  stay through ties or physical friendship. At line 24 another 221
  stay through ties. At 27 the same `TypeNodes.inc` mix occurs as
  in `Type.h:143`. All 90 rows at the OpenMP include on line 32
  stay as dependencies. For example, `Decl` and `Stmt` stay through
  `ASTDeclWriter` and `ASTStmtWriter` respectively. Their chains
  converge on `OMPChildren`, `OMPClauseReader` and the dependency
  `OMPDistScheduleClause`.
- **Attr.h:35.** Map 1 pinned `Attr` and the 413 attribute classes
  via `ASTFwd.h`. At `Attr.h:375`, the same 413 keys share the
  `Attrs.inc` directive with `DelimitAttributeArgument`, which has
  no final stay rule. Map 2 then pinned the remaining split subject,
  `AttributeCommonInfo` at line 37.
- **Type.h:111.** The subjects are `CanQual` (114), `IdentifierInfo`
  (122), `PrintingPolicy` (127), `TemplateArgument` (131),
  `TemplateArgumentListInfo` (132), `TemplateArgumentLoc` (133),
  `TypedefNameDecl` (135, already counted in `ASTFwd.h`) and
  `CanQualType` (139). The `TypeNodes.inc` directive at 143 holds
  64 rows with a tie, two physical friends and two without a stay
  rule, `BoundsAttributedType` and `DeducedType`. For example,
  `AdjustedType` stays through `ASTContext` and `ASTDeclReader`.
- **Type.h:1678.** The member record explicitly reports
  `clang::Container` with cause `no unit key` over bytes
  `[172205,173100)`, the `FunctionEffectIterator` template at
  lines 4806–4834, which contains `friend Container;` at 4807.
  Without a key the planner cannot track and requalify its uses.
  It keeps the root opening and pins the two split functions,
  `IsEnumDeclComplete(EnumDecl *)` and `IsEnumDeclScoped(EnumDecl *)`
  at 8335–8336. The two functions themselves have keys.

The member table uses the final stay explanations. `S1` means a
dependency, `S6` a pin, and `S7` a tie to another declaration.
`PhysicalFriend` records the physical friendship rule. A dash in the
rule column with `abandoned` is the tool's label for an uncommitted
proposed mover. The member span may be an include or enclosing class.
Several readers can give the same member row, which is shown once.

## What the image says

Line numbers below are one-based. The excerpts come from the stored
post-image, with unchanged lines supplied by the checked turn 5 input.
Namespace braces determine scope. Some end comments keep the old name.

### ASTFwd.h, lines 15–20

The overlay leaves this entire file unchanged.

~~~cpp
  15  #define LLVM_CLANG_AST_ASTFWD_H
  16
  17  namespace clang {
  18
  19  class Decl;
  20  #define DECL(DERIVED, BASE) class DERIVED##Decl;
~~~

### Basic/SourceLocation.h

~~~cpp
  32  namespace llvm {
  34  } namespace clang { class SourceManager;
  88  class SourceLocation {
 187  }; } namespace llvm {
 189  inline bool operator==(const ::clang::SourceLocation &LHS, const ::clang::SourceLocation &RHS) {
 199  inline bool operator<(const ::clang::SourceLocation &LHS, const ::clang::SourceLocation &RHS) {
~~~

The class stays in `clang` through `ASTReader`, `MemberExpr`,
`ASTStmtWriter`, `OMPExecutableDirective`, `OMPChildren`,
`OMPClauseReader` and finally the dependency `OMPDistScheduleClause`.
The two free operators are in `llvm`. An unqualified comparison of
two `clang::SourceLocation` operands cannot find those operators by
argument-dependent lookup alone. This is consistent with the invalid
operands reported at `Decl.h:526` and `stl_algobase.h:238`.

### AST/CanonicalType.h

~~~cpp
 212  } namespace clang { using CanQualType = CanQual<Type>;
 216  } } namespace llvm {
 228  #define LLVM_CLANG_CANPROXY_TYPE_ACCESSOR(Accessor)                    \
 229  CanQualType Accessor() const {                                           \
 230  return ::clang::CanQualType::CreateUnsafe(this->getTypePtr()->Accessor());      \
 231  }
 393  namespace llvm {
 418  struct CanProxyAdaptor<::clang::ComplexType> : public CanProxyBase<::clang::ComplexType> {
 419    LLVM_CLANG_CANPROXY_TYPE_ACCESSOR(getElementType)
~~~

The alias is in `clang` both here at 212 and in `Type.h:139` under
the unchanged opening at 111. The macro expands in `llvm` at 419.
The return type at 229 is still bare, while the expression at 230
uses `::clang::CanQualType`. The diagnostic points to the macro
at 228 and the expansion at 419.

### Basic/CharInfo.cpp and Basic/Targets/X86.cpp

In `CharInfo.cpp` the using directive still targets `clang::charinfo`.
The table now belongs to `llvm::charinfo`, as does its declaration
in `Basic/CharInfo.h:17–19`. At 11:17 the reader reported
`use of undeclared identifier 'clang'`.

~~~cpp
  11  using namespace clang::charinfo;
  15  const uint16_t llvm::charinfo::InfoTable[256] = {
~~~

In `Targets/X86.cpp`, the opening and definition use `llvm::targets`,
as does `Targets/X86.h:25–26`. Both using directives retain `clang`.
At 109:24 the reader reported `expected namespace name`.

~~~cpp
  23  namespace llvm {
  24  namespace targets {
 108  using namespace clang;
 109  using namespace clang::targets;
 111  bool llvm::targets::X86TargetInfo::setFPMath(StringRef Name) {
~~~

## Remaining openings

**212 of 914 owned image files** contain 440 occurrences of
`namespace clang {` outside comments and literals. That is 204 headers
and eight implementation files. Of the 836 overlay files, 211 contain
an opening. The unchanged `ASTFwd.h` adds one. A literal search also
counts the example comment in `ASTMatchersMacros.h:36`, yielding 213
files. These are textual openings across the image, without evaluating
conditional compilation.

Five examples under `clang/include/clang` are `AST/ASTFwd.h:17`,
`AST/Attr.h:35`, `AST/Type.h:111`, `AST/CanonicalType.h:212` and
`Basic/SourceLocation.h:34`.

## Evidence checks

Turn 5 used Slip `8c7e7c25cff38d670e1305ee0da43c609f01e774`.
The judgment names overlay
`4ba9e5362e1f3943715d5b22fff0d02c26cb1f4046f5eea217f3ba1d09a56ac6`.
All 914 original inputs matched the saved pre-run SHA-256 inventory.
All 836 post-image blobs matched their recorded lengths and every
interval outside the 128,763 overlay spans matched its original bytes.
The opening records were restricted to member blobs referenced by
the placement-qualified survey. The 483 distinct subject keys match
the opening trace and the adopted pin set exactly.
