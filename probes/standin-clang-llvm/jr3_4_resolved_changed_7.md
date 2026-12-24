# Tool F jr=3 / jr=4: All 7 Resolved-Type Silent-Capture Findings (`ImplicitCastExpr:type`)

Binary: `771a211598cf` (`f68faad24d40` + cherry-pick of `wip/tool-f` `f958ad858b40`).
Judgments: `jr=3` (`mr=2, vr=9223372036854775810`) and `jr=4` (`mr=2, vr=9223372036854775811`), policy `moves clang::PreprocessedEntity`.

## Mechanism

Every one of the 7 rows is a **real silent overload capture** caught by verify with zero compiler diagnostics:
- **Before (MOVED side):** `clang::isDigit(unsigned char)` or `clang::isHexDigit(unsigned char)` (from `clang/Basic/CharInfo.h`, moved into `llvm::`), `ImplicitCastExpr` `FunctionToPointerDecay` type `bool (*)(unsigned char)`, `DeclRefExpr` type `bool (unsigned char)`.
- **After (READ-ONLY destination side):** existing `llvm::isDigit(const char)` or `llvm::isHexDigit(const char)` (from `llvm/ADT/StringExtras.h`, read-only in `llvm::`), `ImplicitCastExpr` type `bool (*)(char)`, `DeclRefExpr` type `bool (char)`.
- Because the call arguments (`*s`, `s[1]`, `*ThisTokBuf`, `DigitTokBegin[i]`, `DiagStr[0]`, `*I`) have type `char`, overload resolution in `llvm::` silently prefers the existing `llvm::...(char)` over the moved `llvm::...(unsigned char)` (exact match vs integral conversion).

## Table of all 7 rows

| # | Call site (`file:line:col`) | Reader | Written call | Pre callee/type (MOVED) | Post callee/type (READ-ONLY dest) | `jr=3` blame & edit | `jr=4` & `mr=3` (`stay-explain.3`) outcome |
|---:|---|---|---|---|---|---|---|
| 1 | `src/clang/lib/Lex/LiteralSupport.cpp:1221:7` | `LiteralSupport.cpp` | `if (isHexDigit(*s) && *s != 'e' && *s != 'E' &&` | `clang::isHexDigit` `bool (unsigned char)` -> `bool (*)(unsigned char)` | `llvm::isHexDigit` `bool (char)` -> `bool (*)(char)` | `unit` on `clang::NumericLiteralParser`; left unqualified | Still refused (`unit`) in `jr=4`; **`mr=3` pinned calling class `clang::NumericLiteralParser`** (`S6`), NOT `isHexDigit` |
| 2 | `src/clang/lib/Lex/LiteralSupport.cpp:1322:36` | `LiteralSupport.cpp` | `if ((c1 == 'x' || c1 == 'X') && (isHexDigit(s[1]) || s[1] == '.')) {` | `clang::isHexDigit` `bool (unsigned char)` -> `bool (*)(unsigned char)` | `llvm::isHexDigit` `bool (char)` -> `bool (*)(char)` | `unit` on `clang::NumericLiteralParser`; left unqualified | Same as #1: still refused (`unit`) in `jr=4`; **`mr=3` pinned `clang::NumericLiteralParser`** (`S6`) |
| 3 | `src/clang/lib/Lex/LiteralSupport.cpp:473:43` | `LiteralSupport.cpp` | `} else if (ThisTokBuf == ThisTokEnd || !isHexDigit(*ThisTokBuf)) {` | `clang::isHexDigit` `bool (unsigned char)` -> `bool (*)(unsigned char)` | `llvm::isHexDigit` `bool (char)` -> `bool (*)(char)` | `edited`: qualified to `!::llvm::isHexDigit(*ThisTokBuf)` | Still refused (`edited`) in `jr=4` (`::llvm::` still resolves to `llvm::isHexDigit(char)`); not pinned |
| 4 | `src/clang/lib/Lex/LiteralSupport.cpp:197:45` | `LiteralSupport.cpp` | `} else if (ThisTokBuf == ThisTokEnd || !isHexDigit(*ThisTokBuf)) {` | `clang::isHexDigit` `bool (unsigned char)` -> `bool (*)(unsigned char)` | `llvm::isHexDigit` `bool (char)` -> `bool (*)(char)` | `edited`: qualified to `!::llvm::isHexDigit(*ThisTokBuf)` | Same as #3: still refused (`edited`) in `jr=4`; not pinned |
| 5 | `src/clang/lib/Lex/PPDirectives.cpp:1445:10` | `PPDirectives.cpp` | `if (!isDigit(DigitTokBegin[i])) {` | `clang::isDigit` `bool (unsigned char)` -> `bool (*)(unsigned char)` | `llvm::isDigit` `bool (char)` -> `bool (*)(char)` | `edited`: qualified to `!::llvm::isDigit(DigitTokBegin[i])` | Still refused (`edited`) in `jr=4` (`::llvm::` still resolves to `llvm::isDigit(char)`); not pinned |
| 6 | `src/clang/lib/Basic/Diagnostic.cpp:902:10` | `Diagnostic.cpp` | `if (!isDigit(DiagStr[0])) {` | `clang::isDigit` `bool (unsigned char)` -> `bool (*)(unsigned char)` | `llvm::isDigit` `bool (char)` -> `bool (*)(char)` | `unit` on `clang::Diagnostic`; left unqualified | Still refused (`unit`) in `jr=4`; **`mr=3` pinned calling class `clang::Diagnostic`** (`S6`), pulling 27 `S7` friend-chain classes + 6 `adl_reach_lost` into `stay-explain.3` |
| 7 | `src/clang/lib/Basic/Diagnostic.cpp:595:12` | `Diagnostic.cpp` | `if (!isDigit(*I) && !isPunctuation(*I)) {` | `clang::isDigit` `bool (unsigned char)` -> `bool (*)(unsigned char)` | `llvm::isDigit` `bool (char)` -> `bool (*)(char)` | `edited`: qualified to `!::llvm::isDigit(*I)` | Still refused (`edited`) in `jr=4` (`::llvm::` still resolves to `llvm::isDigit(char)`); not pinned |

## Note on the two lone diagnostics in `jr=3` / `jr=4`

- `no matching function for call to 'size'`: `src/clang/lib/Basic/DiagnosticIDs.cpp:218` (`static const unsigned StaticDiagInfoSize = std::size(StaticDiagInfo);`) — **`blame=unedited`** (unchanged in post-image; downstream of `StringSizerHelper` / `StaticDiagInfo`).
- Lone **`blame=edited`** diagnostic: `src/clang/unittests/Basic/DiagnosticTest.cpp:105` — `DiagnosticsTestHelper(Diags);` edited to `::llvm::DiagnosticsTestHelper(Diags);` -> `no type named 'DiagnosticsTestHelper' in namespace 'llvm'`.
