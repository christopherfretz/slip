# The first errors of the trial

34 units were asked, 31 images did not parse. These are all of their first errors, by text and place:

images that do not parse: 31, with a first error 31; different (text, place): 3, shown 3

| Images | First error | Source line | Image line | The source says | The image says | Some of the images |
|---|---|---|---|---|---|---|
| 28 | invalid operands to binary expression ('const SourceLocation' and 'SourceLocation') | `src/clang/include/clang/AST/Decl.h:526` | 526 | `bool isGnuLocal() const { return LocStart != getLocation(); }` | `bool isGnuLocal() const { return LocStart != getLocation(); }` | `src/clang/lib/AST/CommentSema.cpp`, `src/clang/lib/Analysis/Dominators.cpp`, `src/clang/lib/CodeGen/ABIInfo.cpp` |
| 2 | invalid operands to binary expression ('::clang::SourceLocation' and '::clang::SourceLocation') | `src/clang/include/clang/Basic/SourceManager.h:1232` | 1232 | `if (Expansion.getEnd() == Range.getEnd())` | `if (Expansion.getEnd() == Range.getEnd())` | `src/clang/lib/StaticAnalyzer/Core/PlistDiagnostics.cpp`, `src/clang/lib/StaticAnalyzer/Core/SarifDiagnostics.cpp` |
| 1 | invalid operands to binary expression ('const Replacement' and 'const Replacement') | `src/clang/include/clang/Tooling/Core/Replacement.h:206` | 206 | `return !(LHS == RHS);` | `return !(LHS == RHS);` | `src/clang/lib/Format/FormatToken.cpp` |

## The three groups: one cause, and it is the choice of units

The lines are the same in the source and in the image in all three. What changed is where the class and its
comparison operators are, so the search by the argument's namespace no longer finds the operators.

1. **`Decl.h:526`, 28 images: a stayer on the old side.** The image of `Basic/SourceLocation.h` has
   `} namespace clang { ...`, then `class SourceLocation` (line 88), and after it `}; } namespace llvm {` with
   `operator==(const ::clang::SourceLocation &, ...)` and `operator!=` (lines 189 and 193). The class stays in `clang`
   by the rule `S2:member`, its free operators move to `llvm`.
2. **`SourceManager.h:1232`, 2 images: the same** class and the same operators, reached first through another header.
3. **`Replacement.h:206`, 1 image: a stayer on the old side, the other way round.** `clang::tooling::operator==` and
   `operator<` stay (`S2:declared_only`: they are declared here and defined in `Replacement.cpp`, which was not asked),
   and `class Replacement` and `operator!=` move to `llvm::tooling`.

**Why they stay:** a class whose used members, or a function whose definition, no unit of the selection defines
stays. 34 units leave out nearly all `.cpp` files of clang, so 3,008 entities stay in the last plan (1,262 in the fourth
pass, of which 1,261 are of an unowned list). So none of the three says anything about all of clang: in the
fourth pass, with every unit, `SourceLocation` moved with its operators. They are not a name clash, not a wrong text
and not a missing hand edit. *Reading:* that a stayer's free operators go without it is a gap of its own, and
it shows only where a class stays.

These errors hide what is behind them: an image stops being useful after its first error, so the trial does not say
which of C1 to C5 is cured, except by the image's text:

| Place | The image of the trial |
|---|---|
| `SemaConcept.h:277` (C3) | `return llvm::subsumes(PDNF, QCNF, E);` |
| `RecursiveASTVisitor.h:631` (C2) | `if (::llvm::detail::isSameMethod(...` |
| `ASTMatchersMacros.h:234` (C2) | **kept**: `: public ::clang::ast_matchers::internal::MatcherInterface<NodeType>`, although the class moves |
| `Analyses.def:70` to `:87` (C5) | `::llvm::PurgeStmt` and the same for the others: later errors in 5 images |

The sites in full, one entry per group of readers: `sites.md`.

- **`SemaConcept.h:277`: no longer kept.** 5 readers, each with the movement state `two_sides`; the claim is `refuse`,
  `spell_rejected: anchor_unnamed`; 2 candidates; the text written is `llvm::subsumes`, and no image fails there. The
  store does not show the candidates' texts. *Reading:* this is not the work of C3. Its candidate is one, and rooted
  (`::llvm::subsumes`); two candidates are what main has where it can name the new qualifier.
- **`ASTMatchersMacros.h:234`: still kept, with C2 merged.** 1 reader (`RegionStore.cpp`), movement `two_sides`; the
  claim is `refuse`, `spell_rejected: admit_image_lookup_failed`; 0 candidates. The macro is `AST_POLYMORPHIC_MATCHER`,
  the name is the base class of a template. The full run has to show whether it is so there too: here the movement
  is missing because of the stayers.

## What the trial ran with

- **Before the hand edits 6 and 7** (yes). The edits 1 to 5 were in. Edits 6 and 7 came from this trial. A test of 7
  units after them: the image has no edit in `Analyses.def` any more.
- The tool: `origin/main` at `e32498b47e93`, and merged into it, in this order, all unreviewed:

| Cause | Branch | Head |
|---|---|---|
| C2 | `wp-1105-qualified-name-in-a-macro-body` | `79a20e281c68` |
| C1 | `wp-1107-directive-decided-by-its-own-readers` | `f8059c6fd4eb` |
| C3 | `wp-1106-dependent-qualified-call-without-a-movement` | `adc416fb67d5` |
| C4 | `wp-1104-unplaced-row-under-the-digest` | `a0cda2d4e982` |

- Their new tests pass on the merge: 51 and 2 for C1 and C2, 34 for the modules of all four together.
