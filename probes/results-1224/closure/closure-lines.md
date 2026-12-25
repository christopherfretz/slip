# Closure run with the comparison of what the compiler emits (WP-713, first part)

This is a trial build, not a release: WP-713's first part, with one throwaway rule and throwaway
evidence lines. Figures are from the runs' logs unless a line says "inferred" or "read".

- **Target:** `support` closure of LLVM (`bench/targets.toml`, commit cd708029e): 409 compile commands, 398 readers, `llvm` -> `mason`
- **Label:** trial build of WP-713 PR 1 + equal undecided rows accepted (with the rows of a synthesized guide, and beside a cleared directive pair); fresh store, gnu++23, x86_64, level 22, libstdc++ 13, g++-13 (13.3.0), destination empty, closed world, engine; two flags restored by a wrapper; source changed in three headers so that clang reads it at C++23
- **Compile flags (most commands):** `-fPIC -fno-semantic-interposition -fvisibility-inlines-hidden -ffunction-sections -fdata-sections -O3 -std=gnu++23 -fno-exceptions -funwind-tables -fno-rtti`
- **The wrapper:** the database has `--gcc-install-dir`, which only clang takes. For the comparison the wrapper leaves it out and adds `-fno-lifetime-dse`, which the original build used.
- **Limit of both runs:** a reader whose compiler alone reads a changed file, but not the front end, is not compared. In the first run no reader was of that kind: the 10 that were not compared read no changed file, neither by the front end nor by the compiler.

Command, the same for both runs but for the binary:

    slip migrate run --db <closure.json> --from llvm --to mason --store <store> \
      --max-rounds 12 --patch <out>/final.patch --vfs <out>/vfs.json --declared <out>/declared.decl \
      --rounds-dir <out>/rounds --summary <out>/summary.json --relative-to <llvm> \
      --closed-world --placement-assumptions \
      <the target's --owned, --readonly, --rebuilt and --unobserved lists> \
      --compiler <g++-13>=<wrapper> --compiler <gcc-13>=<wrapper> \
      --judged-control --judge-rounds 40 -j 40

**Reference:** an earlier run without the comparison published 7,688 names of 7,698 in 846 files (4,024 edits, 2 judgments, 3,491 s).

## Second run: commit 68c57c4e22 (branch `wip/trial-closure-compare`)

Started 2026-12-24 17:30:59 (UTC-5). Limit 3 h. Against the first run it has the repairs of the two false refusals below.
- **Disturbance, 18:21 to 18:23:58:** the machine's null device was a plain file. No compile of the comparison fell into that time: image 1 was compared at 18:15:46, and at 18:24:47 image 2 was still in verify. The verify results written in those minutes were set against those of the first run's image 2: same readers, same sizes within 16 bytes. The log has no error line.

### Image 1, compared at 18:15:46

- 7688 names moved, 846 files changed
- 398 readers: 390 accepted by verify and asked about, 379 equal, 1 refused, 10 not compared (no file they read is changed), 8 not accepted by verify
- refused with "of the source for the image": 0
- refused: `llvm/unittests/Support/JSONTest.cpp`: the compiler emits something else: `movq 88(%rsp), %rdi` became `movq 80(%rsp), %rdi`
  - first at `testing::AssertionResult testing::internal::CmpHelperEQ<mason::json::Object, mason::json::Object>(char const*, char const*, mason::json::Object const&, mason::json::Object const&)`
  - moved names in the difference: 4 units: `llvm::detail::ErrorHolder`, `llvm::detail::ExpectedHolder`, `llvm::json::(anonymous namespace)::CustomStruct`, `llvm::json::Object`

### Image 2, compared at 18:27:14

- 7688 names moved, 846 files changed
- 398 readers: 398 accepted by verify and asked about, 387 equal, 1 refused, 10 not compared (no file they read is changed), 0 not accepted by verify
- refused with "of the source for the image": 0
- refused: `llvm/unittests/Support/JSONTest.cpp`: the compiler emits something else: `movq 88(%rsp), %rdi` became `movq 80(%rsp), %rdi`
  - first at `testing::AssertionResult testing::internal::CmpHelperEQ<mason::json::Object, mason::json::Object>(char const*, char const*, mason::json::Object const&, mason::json::Object const&)`
  - moved names in the difference: 4 units: `llvm::detail::ErrorHolder`, `llvm::detail::ExpectedHolder`, `llvm::json::(anonymous namespace)::CustomStruct`, `llvm::json::Object`
- stays after image 2 (18:27:27): 4 units, reasons emitted 4
  - `llvm::detail::ExpectedHolder`
  - `llvm::detail::ErrorHolder`
  - `llvm::json::(anonymous namespace)::CustomStruct`
  - `llvm::json::Object`

### Image 3, compared at 18:47:26

- 7679 names moved, 846 files changed
- 398 readers: 371 accepted by verify and asked about, 361 equal, 0 refused, 10 not compared (no file they read is changed), 27 not accepted by verify
- refused with "of the source for the image": 0

### Image 4, compared at 18:58:16

- 7679 names moved, 846 files changed
- 398 readers: 379 accepted by verify and asked about, 369 equal, 0 refused, 10 not compared (no file they read is changed), 19 not accepted by verify
- refused with "of the source for the image": 0
- stays after image 4 (18:58:32): 2 units, reasons diagnostic 2
  - `llvm::json::parse`
  - `llvm::json::(anonymous namespace)::s(const llvm::json::Value &)`

### Image 5, compared at 19:15:24

- 7677 names moved, 846 files changed
- 398 readers: 371 accepted by verify and asked about, 361 equal, 0 refused, 10 not compared (no file they read is changed), 27 not accepted by verify
- refused with "of the source for the image": 0

### End

- exit 143, wall time 6480 s, ended 19:18:59
- published: no; the run was stopped before it wrote a summary

### Notes on the second run

- **`Base64Test.cpp` is equal in images 1 and 2** (it was refused in the first run).
- **`JSONTest.cpp`'s difference is a known limit, a right image refused:** the compiler orders some stack slots by names.
- **What the first stay holds in all:** 9 units of 7,688 (7,679 move in image 3). The 4 named ones, and with them by the plan's rules `llvm::json::Value`, `llvm::json::Array`, `llvm::json::OStream`, `operator==(Array, Array)`, `operator==(Value, Value)`. Neither `llvm::StringRef` nor `llvm::Error`.
- **Image 3, 27 readers not accepted by verify** (`JSONTest.cpp` is one of them, so it was not compared):
  - 8 with "expected namespace name", as in image 1 before the repair of that image: `MsgPackDocumentYAML.cpp`, `MicrosoftDemangleNodes.cpp`, `GCStrategy.cpp`, `RemarkSerializer.cpp`, `YAMLRemarkSerializer.cpp`, `Statistic.cpp`, `Timer.cpp`, `YAMLTraits.cpp`
  - 11 with "use of undeclared identifier 'isUTF8'" (`JSON.cpp`, `TimeProfiler.cpp`, `ScopedPrinter.cpp`, `JSONTest.cpp` and others). Read in the image: `isUTF8` moves whole (`JSON.h:85`, `JSON.cpp:693`), but class `llvm::json::Value` stays and uses it at `JSON.h:317` and `:329` inside `LLVM_UNLIKELY(...)`. These two uses got no new spelling (`spell_rejected`, 0 candidates), so they were left as they are. The image does not compile; verify is right.
  - 8 tests with changed findings: `Base64Test.cpp`, `BinaryStreamTest.cpp`, `DataExtractorTest.cpp`, `ErrorTest.cpp`, `MemoryBufferTest.cpp`, `Path.cpp`, `raw_ostream_test.cpp`, `raw_socket_stream_test.cpp`. Read in the rows: at `gtest-printers.h:823` the call went to `llvm::detail::PrintTo` of `ErrorHolder` or `ExpectedHolder` before and goes to gtest's own `testing::internal::PrintTo` after. The holders stay while both `PrintTo` move. The image compiles, but a failing test would print another text; verify is right.
- **Images 3 and 5 list the same 27 readers; image 4 lists 19 of them:**

  | image | first of its plan | not accepted | "expected namespace name" | `isUTF8` | changed findings in tests |
  |---|---|---|---|---|---|
  | 1 | yes | 8 | 8 | 0 | 0 |
  | 2 | no | 0 | 0 | 0 | 0 |
  | 3 | yes | 27 | 8 | 11 | 8 |
  | 4 | no | 19 | 0 | 11 | 8 |
  | 5 | yes | 27 | 8 | 11 | 8 |

  - Images 2 and 3, and images 4 and 5, have a stay between them. A stay starts a new plan, and the first image of every plan repeats the 8 readers with "expected namespace name". They are the same 8 files each time, and the next image of the same plan repairs them.
  - The other 19 are the same readers in images 3, 4 and 5. For 18 of them the evidence is unchanged as well.
  - `JSONTest.cpp` alone has other evidence in image 5: `parse` and `s` stay since the second stay, and their uses in that file (`s`, `CustomStruct`, `parse`) are not declared where they stand.
- **What the second stay adds:** `llvm::json::parse` and `llvm::json::(anonymous namespace)::s`, both for errors of verify in `JSONTest.cpp`. 11 units are held in all (7,677 move in image 5). `isUTF8` and the two `PrintTo` are not among them.
- **Why the run was stopped (19:18:51, by hand, not by its own limit):** image 5 shows the 19 readers of image 4 again and nothing new is held for 18 of them. The uses of `isUTF8` have no candidate, and nothing that decides reads the changed findings of the tests, so a further image would not have helped them (inferred). No stay held `llvm::StringRef` or `llvm::Error`, and no comparison answered with a stay: the rule for that did not apply.
- **What is published: nothing.** An image is published only when no reader is refused, and images 3 to 5 have 19 or 27 that verify does not accept. The reference run without the comparison published 7,688 names in 846 files.
- **What is missing, by cause:**
  - `isUTF8` (11 readers): a name whose new spelling the planner refuses has to stay with the class that uses it, or its use needs a spelling.
  - `PrintTo` (8 readers): a function that is found through its argument's class has to stay when that class stays.
  - stack slots in `JSONTest.cpp`: a difference in the order of stack slots is refused although the program is right.

## First run: commit 0a96cc0d5e (its product code is in the branch's history)

Started 2026-12-24 16:26:40 (UTC-5). Stopped on purpose at 17:18:17, because the stay below held `llvm::StringRef` and `llvm::Error`.

### Image 1, compared at 17:08:51

- 7688 names moved, 846 files changed
- 398 readers: 390 accepted by verify and asked about, 378 equal, 2 refused, 10 not compared (no file they read is changed), 8 not accepted by verify
- refused with "of the source for the image": 0
- refused: `llvm/unittests/Support/JSONTest.cpp`: the compiler emits something else: `... const [clone .constprop.0] [clone .str1],"aMS",@progbits ; .string "\n">(%rip), %rsi` became `... const [clone .constprop.0] [clone .str1.1] ; .string "\n">(%rip), %rsi`
  - first at `mason::Error mason::handleErrorImpl<mason::json::(anonymous namespace)::JSONTest_ParseErrors_Test::TestBody()::{lambda(mason::StringRef, mason::StringRef)#1}::operator()(mason::StringRef, mason::StringRef) const::{lambda(mason::ErrorInfoBase const&)#1}>(std::unique_ptr<mason::ErrorInfoBase, std::default_delete<mason::ErrorInfoBase> >, mason::json::(anonymous namespace)::JSONTest_ParseErrors_Test::TestBody()::{lambda(mason::StringRef, mason::StringRef)#1}::operator()(mason::StringRef, mason::StringRef) const::{lambda(mason::ErrorInfoBase const&)#1}&&)`
  - moved names in the difference: 12 units: `llvm::Error`, `llvm::ErrorInfoBase`, `llvm::StringRef`, `llvm::detail::ErrorHolder`, `llvm::detail::ExpectedHolder`, `llvm::handleErrorImpl`, `llvm::json::(anonymous namespace)::CustomStruct`, `llvm::json::(anonymous namespace)::JSONTest_ParseDeserialize_Test`, `llvm::json::(anonymous namespace)::JSONTest_ParseErrors_Test`, `llvm::json::(anonymous namespace)::JSONTest_Parse_Test`, `llvm::json::Object`
- refused: `llvm/unittests/Support/Base64Test.cpp`: what the compiler emits cannot be compared: the entity map does not tell whether it moved
  - first at `_ZN7testing8internal11MatcherBaseIRKNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEE19MatchAndExplainImplINSA_11ValuePolicyINS0_9EqMatcherIN4llvm9StringRefEEELb0EEEEEDTcldtclsrT_3Getfp_E15MatchAndExplainfp0_clptfp1_L_ZNS_19MatchResultListener6streamEvEEEERKSA_S9_PSJ_`
  - moved names in the difference: 0 units

### Image 2, compared at 17:17:47

- 7688 names moved, 846 files changed
- 398 readers: 398 accepted by verify and asked about, 386 equal, 2 refused, 10 not compared (no file they read is changed), 0 not accepted by verify
- refused with "of the source for the image": 0
- refused: `llvm/unittests/Support/JSONTest.cpp`: the compiler emits something else: `... const [clone .constprop.0] [clone .str1],"aMS",@progbits ; .string "\n">(%rip), %rsi` became `... const [clone .constprop.0] [clone .str1.1] ; .string "\n">(%rip), %rsi`
  - first at `mason::Error mason::handleErrorImpl<mason::json::(anonymous namespace)::JSONTest_ParseErrors_Test::TestBody()::{lambda(mason::StringRef, mason::StringRef)#1}::operator()(mason::StringRef, mason::StringRef) const::{lambda(mason::ErrorInfoBase const&)#1}>(std::unique_ptr<mason::ErrorInfoBase, std::default_delete<mason::ErrorInfoBase> >, mason::json::(anonymous namespace)::JSONTest_ParseErrors_Test::TestBody()::{lambda(mason::StringRef, mason::StringRef)#1}::operator()(mason::StringRef, mason::StringRef) const::{lambda(mason::ErrorInfoBase const&)#1}&&)`
  - moved names in the difference: 12 units: `llvm::Error`, `llvm::ErrorInfoBase`, `llvm::StringRef`, `llvm::detail::ErrorHolder`, `llvm::detail::ExpectedHolder`, `llvm::handleErrorImpl`, `llvm::json::(anonymous namespace)::CustomStruct`, `llvm::json::(anonymous namespace)::JSONTest_ParseDeserialize_Test`, `llvm::json::(anonymous namespace)::JSONTest_ParseErrors_Test`, `llvm::json::(anonymous namespace)::JSONTest_Parse_Test`, `llvm::json::Object`
- refused: `llvm/unittests/Support/Base64Test.cpp`: what the compiler emits cannot be compared: the entity map does not tell whether it moved
  - first at `_ZN7testing8internal11MatcherBaseIRKNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEEE19MatchAndExplainImplINSA_11ValuePolicyINS0_9EqMatcherIN4llvm9StringRefEEELb0EEEEEDTcldtclsrT_3Getfp_E15MatchAndExplainfp0_clptfp1_L_ZNS_19MatchResultListener6streamEvEEEERKSA_S9_PSJ_`
  - moved names in the difference: 0 units
- stays after image 2 (17:18:17): 12 units, reasons emitted 12
  - `llvm::handleErrorImpl`
  - `llvm::detail::ExpectedHolder`
  - `llvm::json::(anonymous namespace)::JSONTest_ParseDeserialize_Test`
  - `llvm::detail::ErrorHolder`
  - `llvm::handleErrorImpl(std::unique_ptr<llvm::ErrorInfoBase>)`
  - `llvm::json::(anonymous namespace)::CustomStruct`
  - `llvm::json::Object`
  - `llvm::json::(anonymous namespace)::JSONTest_ParseErrors_Test`
  - `llvm::Error`
  - `llvm::json::(anonymous namespace)::JSONTest_Parse_Test`
  - `llvm::StringRef`
  - `llvm::ErrorInfoBase`

### End

- exit 143, wall time 3107 s, ended 17:18:27
- published: no; the run was stopped before it wrote a summary

### Notes on the first run

- **Verify's rejections in image 1:** 8 readers, all with "expected namespace name": `YAMLTraits.cpp`, `Statistic.cpp`, `Timer.cpp` (lib/Support), `RemarkSerializer.cpp`, `YAMLRemarkSerializer.cpp` (lib/Remarks), `MicrosoftDemangleNodes.cpp`, `MsgPackDocumentYAML.cpp`, `GCStrategy.cpp`. Image 2 has other text in exactly these 8 files, and verify accepts all 398 readers.
- **The 10 readers not compared**, the same in both images: `AutoConvert.cpp`, `regcomp.c`, `regerror.c`, `regexec.c`, `regfree.c`, `regstrlcpy.c`, `blake3.c`, `blake3_dispatch.c`, `blake3_neon.c`, `blake3_portable.c`.
- **Time of the comparison:** at most 128 s for image 1 and at most 27 s for image 2, with load averages of about 70 and 95. Image 2 reuses the compiled texts of what did not change; every comparison is made anew.
- **`JSONTest.cpp`, first difference: a false refusal.** g++ writes a section's flags only at its first mention, and the comparison did not know the short form. Seen in the assembly of the reference run's image.
- **`Base64Test.cpp`: a false refusal.** `c++filt` 2.44 does not read the symbol, and the reader of mangled names took `7__cxx11` + `12basic_string` for a longer length.
- **Price of the stay:** not known. The run ended before the next image.
