# Tool F2 jr=4 Follow-Up Facts (using_directive, RISCV namespace, Lanai BitmaskEnum keys)

## 1. `using namespace clang;` in post-image (`Diagnostic.cpp`, `Lanai.cpp`, and accepted readers)

### `src/clang/lib/Basic/Diagnostic.cpp` (in overlay=True)
Pre:
```cpp
  35: #include <cstdint>
  36: #include <cstring>
  37: #include <limits>
  38: #include <string>
  39: #include <utility>
  40: #include <vector>
  41: 
  42: using namespace clang;
  43: 
  44: const StreamingDiagnostic &clang::operator<<(const StreamingDiagnostic &DB,
  45:                                              DiagNullabilityKind nullability) {
  46:   DB.AddString(
  47:       ("'" +
  48:        getNullabilitySpelling(nullability.first,
  49:                               /*isContextSensitive=*/nullability.second) +
  50:        "'")
```
Post (jr=4 overlay):
```cpp
  35: #include <cstdint>
  36: #include <cstring>
  37: #include <limits>
  38: #include <string>
  39: #include <utility>
  40: #include <vector>
  41: 
  42: using namespace clang;
  43: 
  44: const ::llvm::StreamingDiagnostic &llvm::operator<<(const StreamingDiagnostic &DB,
  45:                                              DiagNullabilityKind nullability) {
  46:   DB.AddString(
  47:       ("'" +
  48:        getNullabilitySpelling(nullability.first,
  49:                               /*isContextSensitive=*/nullability.second) +
  50:        "'")
```

### `src/clang/lib/Basic/Targets/Lanai.cpp` (in overlay=True)
Pre:
```cpp
  12: 
  13: #include "Lanai.h"
  14: #include "clang/Basic/MacroBuilder.h"
  15: #include "llvm/ADT/StringSwitch.h"
  16: 
  17: using namespace clang;
  18: using namespace clang::targets;
  19: 
  20: const char *const LanaiTargetInfo::GCCRegNames[] = {
  21:     "r0",  "r1",  "r2",  "r3",  "r4",  "r5",  "r6",  "r7",  "r8",  "r9",  "r10",
  22:     "r11", "r12", "r13", "r14", "r15", "r16", "r17", "r18", "r19", "r20", "r21",
  23:     "r22", "r23", "r24", "r25", "r26", "r27", "r28", "r29", "r30", "r31"
  24: };
```
Post (jr=4 overlay):
```cpp
  12: 
  13: #include "Lanai.h"
  14: #include "clang/Basic/MacroBuilder.h"
  15: #include "llvm/ADT/StringSwitch.h"
  16: 
  17: using namespace clang;
  18: using namespace ::llvm::targets;
  19: 
  20: const char *const llvm::targets::LanaiTargetInfo::GCCRegNames[] = {
  21:     "r0",  "r1",  "r2",  "r3",  "r4",  "r5",  "r6",  "r7",  "r8",  "r9",  "r10",
  22:     "r11", "r12", "r13", "r14", "r15", "r16", "r17", "r18", "r19", "r20", "r21",
  23:     "r22", "r23", "r24", "r25", "r26", "r27", "r28", "r29", "r30", "r31"
  24: };
```

### Accepted readers (26 total) that contain `using namespace clang;` in pre-image: **16**
- `src/clang/lib/Basic/CLWarnings.cpp`
- `src/clang/lib/Basic/DarwinSDKInfo.cpp`
- `src/clang/lib/Basic/ExpressionTraits.cpp`
- `src/clang/lib/Basic/FileSystemStatCache.cpp`
- `src/clang/lib/Basic/LangOptions.cpp`
- `src/clang/lib/Basic/LangStandards.cpp`
- `src/clang/lib/Basic/ObjCRuntime.cpp`
- `src/clang/lib/Basic/OpenMPKinds.cpp`
- `src/clang/lib/Basic/SanitizerSpecialCaseList.cpp`
- `src/clang/lib/Basic/Sanitizers.cpp`
- `src/clang/lib/Basic/TokenKinds.cpp`
- `src/clang/lib/Basic/TypeTraits.cpp`
- `src/clang/lib/Lex/PreprocessingRecord.cpp`
- `src/clang/unittests/Basic/CharInfoTest.cpp`
- `src/clang/unittests/Basic/DarwinSDKInfoTest.cpp`
- `src/clang/unittests/Basic/SanitizersTest.cpp`

Sample accepted reader `src/clang/lib/Basic/CLWarnings.cpp` around line 17 (in overlay=True):
Pre:
```cpp
  13: #include "clang/Basic/CLWarnings.h"
  14: #include "clang/Basic/DiagnosticCategories.h"
  15: #include <optional>
  16: 
  17: using namespace clang;
  18: 
  19: std::optional<diag::Group>
  20: clang::diagGroupFromCLWarningID(unsigned CLWarningID) {
  21:   switch (CLWarningID) {
  22:   case 4005: return diag::Group::MacroRedefined;
```
Post (jr=4 overlay):
```cpp
  13: #include "clang/Basic/CLWarnings.h"
  14: #include "clang/Basic/DiagnosticCategories.h"
  15: #include <optional>
  16: 
  17: using namespace ::llvm;
  18: 
  19: std::optional<llvm::diag::Group>
  20: llvm::diagGroupFromCLWarningID(unsigned CLWarningID) {
  21:   switch (CLWarningID) {
  22:   case 4005: return diag::Group::MacroRedefined;
```

All 26 accepted readers:
- `src/clang/lib/Basic/CLWarnings.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/CharInfo.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/CodeGenOptions.cpp` (pre `using namespace clang`: False, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/Cuda.cpp` (pre `using namespace clang`: False, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/DarwinSDKInfo.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/DiagnosticOptions.cpp` (pre `using namespace clang`: False, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/ExpressionTraits.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/FileSystemStatCache.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/LangOptions.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/LangStandards.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/MakeSupport.cpp` (pre `using namespace clang`: False, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/ObjCRuntime.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/OpenMPKinds.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: True)
- `src/clang/lib/Basic/OperatorPrecedence.cpp` (pre `using namespace clang`: False, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/SanitizerSpecialCaseList.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/Sanitizers.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/Stack.cpp` (pre `using namespace clang`: False, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/TargetID.cpp` (pre `using namespace clang`: False, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/TokenKinds.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/TypeTraits.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/Version.cpp` (pre `using namespace clang`: False, pre `using namespace llvm`: False)
- `src/clang/lib/Basic/XRayInstr.cpp` (pre `using namespace clang`: False, pre `using namespace llvm`: False)
- `src/clang/lib/Lex/PreprocessingRecord.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)
- `src/clang/unittests/Basic/CharInfoTest.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: True)
- `src/clang/unittests/Basic/DarwinSDKInfoTest.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: True)
- `src/clang/unittests/Basic/SanitizersTest.cpp` (pre `using namespace clang`: True, pre `using namespace llvm`: False)


### Accepted reader with BOTH `using namespace llvm;` and `using namespace clang;` (`src/clang/unittests/Basic/CharInfoTest.cpp`)
Post (jr=4 overlay):
```cpp
  12: using namespace llvm;
  13: using namespace clang;
  17:   using namespace ::llvm::charinfo;
```
- In accepted readers that did NOT already have `using namespace llvm;` (`CLWarnings.cpp:17`, `Sanitizers.cpp:19`), `using namespace clang;` was rewritten to `using namespace ::llvm;`.
- In `Diagnostic.cpp:42` and `Lanai.cpp:17` (refused), `using namespace clang;` was kept alone (no second directive written beside it) because those files include a staying entity under `clang` (`isDigit` / `TargetOptions`), so `using namespace clang;` parsed in `jr=3` without `expected namespace name` and was never stepped to `using namespace ::llvm;`.

## 2. `RISCVVIntrinsicUtils.cpp`: pre-image `namespace llvm::RISCV` and `Added namespace` finding

Read-only `llvm/` headers read by `RISCVVIntrinsicUtils.cpp` that open `namespace RISCV` (0 hits):

All `RISCVVIntrinsicUtils.cpp` `jr=4` refutations touching `namespace` (or non-using_declaration):
```json
{
  "reader": "e4ee573275d430b5cb341e7d81dc40b81de0623ffbd607a56312224c6daa1b68",
  "reason": "finding",
  "blame": "unattributed",
  "target": null,
  "evidence": {
    "kind": "Added",
    "key": "43213c2ca810f6ad88e4e19a8b9ffe286b114b303e49f4b0fc84e8508d3fb7db",
    "file": "",
    "pre": {
      "path": "",
      "offset": null,
      "content": null,
      "line": 0,
      "column": 0,
      "node": "",
      "what": ""
    },
    "post": {
      "path": "src/clang/include/clang/Support/RISCVVIntrinsicUtils.h",
      "offset": 796,
      "content": "1f8526e9a0c085cd7cf11d4264ce948de4dccf618f15e76aff40d0be82d614b2",
      "line": 28,
      "column": 11,
      "node": "namespace",
      "what": ""
    }
  }
}
```
Verify shard `verdict.findings` row:
```json
{
  "kind": "added",
  "key": "43213c2ca810f6ad88e4e19a8b9ffe286b114b303e49f4b0fc84e8508d3fb7db",
  "file": "",
  "pre": null,
  "post": "f5b71f99712560164574c0d0763098479599bccc9ff354c4b5be561a3e367955",
  "name": "llvm::RISCV (the dependency's part of llvm::RISCV)",
  "where": {
    "pre": {
      "file": "",
      "line": 0,
      "column": 0,
      "node": "",
      "what": ""
    },
    "post": {
      "file": "src/clang/include/clang/Support/RISCVVIntrinsicUtils.h",
      "line": 28,
      "column": 11,
      "node": "namespace",
      "what": ""
    }
  }
}
```


PRE-image `slip units` namespace units matching `RISCV` in `RISCVVIntrinsicUtils.cpp`:
```
31558c50694c5d8b namespace tu - clang::RISCV
```
PRE-image `Bitmask` `using_declaration` units in `RISCVVIntrinsicUtils.cpp`:
```
b63b39fc34c0066d using_declaration declared - clang::RISCV::<using ::llvm::BitmaskEnumDetail::any>
ec026f62fcd43dbd using_declaration declared - clang::RISCV::<using ::llvm::BitmaskEnumDetail::operator&=>
dda029080abfba8a using_declaration declared - clang::RISCV::<using ::llvm::BitmaskEnumDetail::operator&>
7cc1653a65cf050f using_declaration declared - clang::RISCV::<using ::llvm::BitmaskEnumDetail::operator^=>
06190b52085c1ea2 using_declaration declared - clang::RISCV::<using ::llvm::BitmaskEnumDetail::operator^>
96ce2a1fcd20bf32 using_declaration declared - clang::RISCV::<using ::llvm::BitmaskEnumDetail::operator|=>
138b81c78ed98072 using_declaration declared - clang::RISCV::<using ::llvm::BitmaskEnumDetail::operator|>
9e475b005f44b78b using_declaration declared - clang::RISCV::<using ::llvm::BitmaskEnumDetail::operator~>
05c6316b392dd51f using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::any>
3b63d0d08af45ce7 using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator&=>
4165e15f621ae339 using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator&>
2b5abe1b8fee3da6 using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator^=>
0fedb30d09dfee2f using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator^>
7f4d6efca4469b4d using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator|=>
cdf3cd170958f20f using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator|>
5949fa4bf1f056db using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator~>
```
## 3. `Lanai.cpp`: direct `using_declaration` units under `llvm::` and `clang::` (pre vs post)

### PRE-image direct `llvm::<using ...>` (8 units — all at `src/llvm/include/llvm/ADT/BitmaskEnum.h:189`):
```
05c6316b392dd51f using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::any>
3b63d0d08af45ce7 using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator&=>
4165e15f621ae339 using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator&>
2b5abe1b8fee3da6 using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator^=>
0fedb30d09dfee2f using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator^>
7f4d6efca4469b4d using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator|=>
cdf3cd170958f20f using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator|>
5949fa4bf1f056db using_declaration declared - llvm::<using ::llvm::BitmaskEnumDetail::operator~>
```

### PRE-image `clang::<using ::llvm::BitmaskEnumDetail::...>` (8 units — all at `src/clang/include/clang/Basic/BitmaskEnum.h:21`):
```
8d9258bfe22615b6 using_declaration declared - clang::<using ::llvm::BitmaskEnumDetail::any>
60a203176c6e64e9 using_declaration declared - clang::<using ::llvm::BitmaskEnumDetail::operator&=>
1e7557b2d7ce64ea using_declaration declared - clang::<using ::llvm::BitmaskEnumDetail::operator&>
98525cbfb561e01e using_declaration declared - clang::<using ::llvm::BitmaskEnumDetail::operator^=>
1193148cba4d245e using_declaration declared - clang::<using ::llvm::BitmaskEnumDetail::operator^>
8c351204742b425b using_declaration declared - clang::<using ::llvm::BitmaskEnumDetail::operator|=>
1a5c27f732cf037b using_declaration declared - clang::<using ::llvm::BitmaskEnumDetail::operator|>
491eb9cc91e4f964 using_declaration declared - clang::<using ::llvm::BitmaskEnumDetail::operator~>
```

### POST-image (`vr=9223372036854775811`) non-indeterminate `verdict.findings` for `Lanai.cpp` (20 rows — showing exact key collision where the 8 moved `clang::` using-declarations take the exact 8 pre-existing `llvm::` keys, multiplicity 1 -> 2):
```
removed  1193148cba4d245e62a415316a428eb6452979e6914bfbbf9e4f64ffe90b61dc  clang::<using ::llvm::BitmaskEnumDetail::operator^>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "src/clang/include/clang/Basic/BitmaskEnum.h", "line": 21, "column": 3, "node": "using_declaration", "what": ""}, "post": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}}
removed  1a5c27f732cf037b2e983bcdb6951580e4360b31a657a492486a54ec6f24ff91  clang::<using ::llvm::BitmaskEnumDetail::operator|>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "src/clang/include/clang/Basic/BitmaskEnum.h", "line": 21, "column": 3, "node": "using_declaration", "what": ""}, "post": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}}
removed  1e7557b2d7ce64ea8a0c096607987ceea7da5ec27d6afc5d3f290e3abbbac938  clang::<using ::llvm::BitmaskEnumDetail::operator&>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "src/clang/include/clang/Basic/BitmaskEnum.h", "line": 21, "column": 3, "node": "using_declaration", "what": ""}, "post": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}}
removed  491eb9cc91e4f96401f2561e38ca2bef5eb148a12de8c45dcb08153b434fa11e  clang::<using ::llvm::BitmaskEnumDetail::operator~>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "src/clang/include/clang/Basic/BitmaskEnum.h", "line": 21, "column": 3, "node": "using_declaration", "what": ""}, "post": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}}
removed  60a203176c6e64e90920114cfb4a1c29062c476677c323233e6aca58097754fa  clang::<using ::llvm::BitmaskEnumDetail::operator&=>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "src/clang/include/clang/Basic/BitmaskEnum.h", "line": 21, "column": 3, "node": "using_declaration", "what": ""}, "post": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}}
removed  8c351204742b425b64330eb4fd7f6465fa01b90d735cccc52ff36afc120b5d93  clang::<using ::llvm::BitmaskEnumDetail::operator|=>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "src/clang/include/clang/Basic/BitmaskEnum.h", "line": 21, "column": 3, "node": "using_declaration", "what": ""}, "post": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}}
removed  8d9258bfe22615b6c785e1f9c8d76522a450c1fd625b650701b32829eeda1112  clang::<using ::llvm::BitmaskEnumDetail::any>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "src/clang/include/clang/Basic/BitmaskEnum.h", "line": 21, "column": 3, "node": "using_declaration", "what": ""}, "post": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}}
removed  98525cbfb561e01e6cf04e92be64fa5ea9b7f61688db9421de2362ceb8bf89fe  clang::<using ::llvm::BitmaskEnumDetail::operator^=>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "src/clang/include/clang/Basic/BitmaskEnum.h", "line": 21, "column": 3, "node": "using_declaration", "what": ""}, "post": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}}
removed  10eb607288490b3523eb61336d2eacb0c36d045726645809ea855811ef39e716  <using_directive clang>  file=src/clang/lib/Basic/Targets/Lanai.cpp  where={"pre": {"file": "src/clang/lib/Basic/Targets/Lanai.cpp", "line": 17, "column": 1, "node": "using_directive", "what": ""}, "post": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}}
added    05c6316b392dd51fa2611d2d61066d8ae0c121d3efbd934ad37b6ce9c320f07e  llvm::<using ::llvm::BitmaskEnumDetail::any>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}, "post": {"file": "src/llvm/include/llvm/ADT/BitmaskEnum.h", "line": 189, "column": 1, "node": "using_declaration", "what": ""}}
added    0fedb30d09dfee2f50af519327bfcee23b9a96269f0bc8a2d85b09b9511ab078  llvm::<using ::llvm::BitmaskEnumDetail::operator^>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}, "post": {"file": "src/llvm/include/llvm/ADT/BitmaskEnum.h", "line": 189, "column": 1, "node": "using_declaration", "what": ""}}
added    2b5abe1b8fee3da6b5cffd1e2717de669c1653072764d801353d303822884d5f  llvm::<using ::llvm::BitmaskEnumDetail::operator^=>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}, "post": {"file": "src/llvm/include/llvm/ADT/BitmaskEnum.h", "line": 189, "column": 1, "node": "using_declaration", "what": ""}}
added    3b63d0d08af45ce7252ff7e39c67deee8a3dbf993edfee21b2b877b579d1bd53  llvm::<using ::llvm::BitmaskEnumDetail::operator&=>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}, "post": {"file": "src/llvm/include/llvm/ADT/BitmaskEnum.h", "line": 189, "column": 1, "node": "using_declaration", "what": ""}}
added    4165e15f621ae339f611689f2a2865b1bfc1213e13656b5d5efee96261f5bd11  llvm::<using ::llvm::BitmaskEnumDetail::operator&>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}, "post": {"file": "src/llvm/include/llvm/ADT/BitmaskEnum.h", "line": 189, "column": 1, "node": "using_declaration", "what": ""}}
added    5949fa4bf1f056dbb9a3326f013c0486b534567c2ac583970f38e200ad11c260  llvm::<using ::llvm::BitmaskEnumDetail::operator~>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}, "post": {"file": "src/llvm/include/llvm/ADT/BitmaskEnum.h", "line": 189, "column": 1, "node": "using_declaration", "what": ""}}
added    7f4d6efca4469b4dd7ca13bef55d08dce1006e7a17fbd50df749c32755dafb6c  llvm::<using ::llvm::BitmaskEnumDetail::operator|=>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}, "post": {"file": "src/llvm/include/llvm/ADT/BitmaskEnum.h", "line": 189, "column": 1, "node": "using_declaration", "what": ""}}
added    cdf3cd170958f20f53facee40d56b4eedb559c10614f9f5218266023b7ba607c  llvm::<using ::llvm::BitmaskEnumDetail::operator|>  file=src/clang/include/clang/Basic/BitmaskEnum.h  where={"pre": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}, "post": {"file": "src/llvm/include/llvm/ADT/BitmaskEnum.h", "line": 189, "column": 1, "node": "using_declaration", "what": ""}}
added    c869ae37aaa8f8492fea09cf71f668f08936b8f9e997a865d02a4e1befa0499e  <using_directive clang (the part the rule moves)>  file=src/clang/lib/Basic/Targets/Lanai.cpp  where={"pre": {"file": "", "line": 0, "column": 0, "node": "", "what": ""}, "post": {"file": "src/clang/lib/Basic/Targets/Lanai.cpp", "line": 17, "column": 1, "node": "using_directive", "what": "does not name `llvm` (opened in src/clang/include/clang/Basic/MacroBuilder.h)"}}
derived_changed 7f5cdd23401809b7061de96359222244bd634830e078692347c94c3f263fe7a7  llvm::hashing::detail::get_hashable_data<llvm::hash_code>(const llvm::hash_code &)::<definition>  file=src/llvm/include/llvm/ADT/Hashing.h  where={"pre": {"file": "src/llvm/include/llvm/ADT/Hashing.h", "line": 366, "column": 3, "node": "DeclStmt", "what": ""}, "post": {"file": "src/llvm/include/llvm/ADT/Hashing.h", "line": 366, "column": 3, "node": "DeclStmt", "what": ""}}
derived_changed 8b2314843f681002a115c40d4ed1310949242f4819837e7ab4a78c3c5f6d4156  llvm::hashing::detail::get_hashable_data<llvm::VersionTuple>(const llvm::VersionTuple &)::<definition>  file=src/llvm/include/llvm/ADT/Hashing.h  where={"pre": {"file": "src/llvm/include/llvm/ADT/Hashing.h", "line": 366, "column": 3, "node": "DeclStmt", "what": ""}, "post": {"file": "src/llvm/include/llvm/ADT/Hashing.h", "line": 366, "column": 3, "node": "DeclStmt", "what": ""}}
```
