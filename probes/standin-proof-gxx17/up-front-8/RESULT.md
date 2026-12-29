renames written 1 of 4; refused readers 1 (causes: GoogleTest stringizes the test name in CharInfoTest.cpp for all three function requests); renamed tree: builds yes, tests 81 passed / 3 skipped / 0 failed (baseline 81 / 3 / 0)

Stand-in reduced from real code, Clang Basic into full LLVM. GNU++23,
g++ 13.3.0 and libstdc++ 13, aarch64, level 22, closed world, `-DNDEBUG`.
UNLANDED TOOL `d43951c407db32f550be21cbf971c5f66b53913b` with Kiln
`2256e2bda3935de52fd03421637bb97e4314432e`. Records alone decided the
renames. The build and tests are independent checks of the resulting copy.

machine: aarch64, Debian 13, 16 GiB shared pool.

## Run conditions

The original, the working copy at `$RECIPE_WORK/wp-959/tree` and the
per-rename stores are on the build volume (`/build`). The original
was kept separate. We used one fresh closed-world plan and store per
rename with all 104 commands selected. Each request used `--free-in llvm
--write` with the same 318 owned files. Each function used `--kind function`.
The four overloads of `isASCII` formed one request. The initial `isDigit`
attempt stopped during mapping when the measurement was paused. It made
no edits and gave no verdict. The completed attempt used a fresh store.

This tool predates the change to leave all places compiled by no build.
In a complete closed world its default can write an uncompiled place
unjudged when all readers classify it as a dropped argument and the edit
passes the overlap checks. Other uncompiled places are left and reported.
See `transform/rename.rs` and `transform/unjudged.rs`. No strict-residue
or publication override was used. Counts below distinguish edits in the
proposed image from files actually changed. [Reader details](readers.tsv)
list the fresh-name checks. Memory is peak sampled pool use less inactive
file pages. Wall times cover the rename itself, excluding planning.

## Which collisions remain

All four proposed replacement names passed `--free-in llvm`. Only the
class declaration changed on disk. The declaration locations below are
relative to `src/clang/include/clang/Basic/`.

| Request | Declaration on the retained copy | Collision gone | Proposed written unjudged | Actually written unjudged |
|---|---|---|---:|---:|
| TargetOptions | `TargetOptionsClang`, TargetOptions.h:26 | yes | 0 | 0 |
| isDigit | `isDigit`, CharInfo.h:114 | no | 2 | 0 |
| isHexDigit | `isHexDigit`, CharInfo.h:144 | no | 0 | 0 |
| isASCII | `isASCII`, CharInfo.h:41,45,48,49 | no | 0 | 0 |

The two unjudged proposals were calls inside `assert` in Diagnostic.cpp.
With `-DNDEBUG` every build drops those arguments. The refused write
left them in their original form. The three function requests each
refused one reader, always the same file.

## What the macros changed

The failing token is the second argument to `TEST` in CharInfoTest.cpp.
GoogleTest forwards it through `GTEST_TEST` to `GTEST_TEST_`
(gtest.h:2176,2169). It pastes the spelling into the class name and
stringizes it as `#test_name` for registration
(internal/gtest-internal.h:1518,1550). The proposed edit leaves that
argument alone. The preprocessor records its stringization.
`crates/slip_kiln/src/fresh_name.rs:461` maps `Fate::Stringized` to
the reason quoted for each request below.

The only changed strings reported are the stringized arguments of the
edited assertions. The edited calls themselves also acquire the new
spelling. `EXPECT_TRUE` and `EXPECT_FALSE` forward their arguments
to macros using `#condition` (gtest.h:1807,1811 and 1792,1795).
For each request, the report lists one changed `TestBody()` and the
shard records `verify.relaxed.strings = 1`. The counts for
`digest.relax.sites.strings` are 13, 13 and 8 respectively. These match
both the markers and the edits in the reader. Comparing the proposed
lines with the source showed only the callee spelling changed in each
argument. The unchanged registration name is the separate reason the
records check failed.

For every release I checked N1, N2, N3 and the records result in the
report, matched the key count to `verify.outcome.equal_undecided` in
the corresponding shard and checked for differing rows. All checks
passed. For each refusal I compared the paired digests of every finding
and checked the quoted records result against the shard. Equal digests
alone did not release this reader.

## Procedure

Each plan used a fresh store. The array `owned` contains one `--owned`
and path pair per owned file. The plan prints `plan <id>` on its first
line. The class request used the following arguments, with the same
options and `--kind function` for the subsequent requests.

```sh
slip plan --closed-world --db "$DB" --store "$STORE"
slip rename --from clang::TargetOptions --to TargetOptionsClang --kind class --free-in llvm --write --plan "$plan" --store "$STORE" "${owned[@]}" --report "$REPORT" --findings 100000 --locate 100000 --memory 9G
```

I did not try `rename --db` directly. No compiled comparison, hand edit
or change of tool entered any decision.

## Build and tests

I rebuilt all 104 translation units on a separate copy of the final
tree using g++ 13 and the GNU++23 database, omitting the front end's
`--gcc-install-dir` argument. I recreated the clangSupport, clangBasic
and clangLex archives and linked BasicTests. The test list matched the
saved original listing byte for byte. All 84 per-test outcomes matched
the original, including the three skips. BasicTests exited 0.

The 318 owned files in the retained copy still match the class result
by SHA-256 and modification time. The 38 written files matched the
proposed class image byte for byte. All 318 files in the original
retained their initial hashes and modification times. Earlier stores,
precompiled headers and images were not used for these renames.

## `clang::TargetOptions` → `TargetOptionsClang`

Exit 0, `verified_by_outcome`. Changed 38 files on disk. Wall 254.65 s, peak 8.85 GiB.

```text
edit 137 in 38 file(s); shared 112; most observers 41; nested 0
verify: verified 0, unchanged 63, mismatch 41, not_parsed 0, unverifiable 0, never_parsed 0, failed 0
tier by_outcome: strict 63, by_outcome 41, not_accepted 0
decided by records: 41, of which fresh_name: 41 readers, 142741 keys
agreement: stale 0, unused rules 0
spellings: passed 136, failed 0
residue: dependent 0, not_compiled 0, not_planned 0; mentions 2
renamed 137 places; 0 written unjudged; 0 left
```

Strict 63 (63 unchanged), other outcome 0, fresh name 41 (142,741 keys), refused 0.

First residue places, including mentions, in report order

- `residue mention: src/clang/include/clang/Basic/TargetOptions.h:1:10`
- `residue mention: src/clang/include/clang/Basic/TargetOptions.h:10:24`

## `clang::isDigit` → `isDigitChar`

Exit 1, `not_verified`. Changed 0 files on disk. Wall 237.72 s, peak 10.32 GiB.

```text
edit 26 in 9 file(s); shared 2; most observers 17; nested 0
verify: verified 0, unchanged 87, mismatch 17, not_parsed 0, unverifiable 0, never_parsed 0, failed 0
tier not_accepted: strict 87, by_outcome 16, not_accepted 1
decided by records: 16, of which fresh_name: 16 readers, 93259 keys
agreement: stale 0, unused rules 0
spellings: passed 23, failed 0
residue: dependent 0, not_compiled 3, not_planned 0; mentions 0
renamed 24 places; 2 written unjudged; 1 left
```

Strict 87 (87 unchanged), other outcome 0, fresh name 16 (93,259 keys), refused 1.

First residue places, including mentions, in report order

- `place src/clang/lib/Basic/Diagnostic.cpp:921:12: dropped_argument, not judged, compiled in no build`
- `place src/clang/lib/Basic/Diagnostic.cpp:929:33: dropped_argument, not judged, compiled in no build`
- `place src/clang/unittests/Basic/CharInfoTest.cpp:159:20: made_operand, left`

The counts above describe the proposed image. The write was refused and no file changed.


### Refusal in CharInfoTest.cpp

In `CharInfoTest.cpp:159:20`, `TEST(CharInfoTest, isDigit) {` uses the old spelling as a GoogleTest test name. The proposed edit leaves that argument untouched. N1, N2 and N3 all hold. The separate records check fails.

```text
records fails: a macro makes a string of the name: isDigit at src/clang/unittests/Basic/CharInfoTest.cpp:159:20
note: stringised argument changed src/clang/unittests/Basic/CharInfoTest.cpp CharInfoTest_isDigit_Test::TestBody() (13)
```

Preprocessor finding from the verification record, with the file relative to the stand-in root

```json
{"state": "fails", "why": "a macro makes a string of the name", "name": "isDigit", "file": "src/clang/unittests/Basic/CharInfoTest.cpp", "line": 159, "column": 20}
```

The proposed calls change on 13 lines in the test body, beginning at line 160 with `EXPECT_TRUE(isDigit('0'));` → `EXPECT_TRUE(isDigitChar('0'));`. The report counts 13 string markers. The reader has 1,861 indeterminate rows. Each has identical source and image digests. The remaining R3 group is `unaccounted substitution/row-unresolved` on 15 satisfaction keys. The reader’s first listed indeterminate row follows.

```json
{
  "kind": "derived_indeterminate",
  "key": "592af5ec7b2e0c1c71a3c3b9c7d10666e44dbcccf7f4a3331a91e2f59a47bf38",
  "file": "",
  "pre": "798363ebb6ea6712d8dd6132d792946fb91d34e3a9b05cb0e401fd9101b1c14a",
  "post": "798363ebb6ea6712d8dd6132d792946fb91d34e3a9b05cb0e401fd9101b1c14a",
  "name": "<substitution unkeyed default_arg>",
  "where": null
}
```

## `clang::isHexDigit` → `isHexDigitChar`

Exit 1, `not_verified`. Changed 0 files on disk. Wall 234.59 s, peak 10.32 GiB.

```text
edit 20 in 4 file(s); shared 2; most observers 17; nested 0
verify: verified 0, unchanged 87, mismatch 17, not_parsed 0, unverifiable 0, never_parsed 0, failed 0
tier not_accepted: strict 87, by_outcome 16, not_accepted 1
decided by records: 16, of which fresh_name: 16 readers, 93259 keys
agreement: stale 0, unused rules 0
spellings: passed 19, failed 0
residue: dependent 0, not_compiled 1, not_planned 0; mentions 0
renamed 20 places; 0 written unjudged; 1 left
```

Strict 87 (87 unchanged), other outcome 0, fresh name 16 (93,259 keys), refused 1.

First residue places, including mentions, in report order

- `place src/clang/unittests/Basic/CharInfoTest.cpp:180:20: made_operand, left`

The counts above describe the proposed image. The write was refused and no file changed.


### Refusal in CharInfoTest.cpp

In `CharInfoTest.cpp:180:20`, `TEST(CharInfoTest, isHexDigit) {` uses the old spelling as a GoogleTest test name. The proposed edit leaves that argument untouched. N1, N2 and N3 all hold. The separate records check fails.

```text
records fails: a macro makes a string of the name: isHexDigit at src/clang/unittests/Basic/CharInfoTest.cpp:180:20
note: stringised argument changed src/clang/unittests/Basic/CharInfoTest.cpp CharInfoTest_isHexDigit_Test::TestBody() (13)
```

Preprocessor finding from the verification record, with the file relative to the stand-in root

```json
{"state": "fails", "why": "a macro makes a string of the name", "name": "isHexDigit", "file": "src/clang/unittests/Basic/CharInfoTest.cpp", "line": 180, "column": 20}
```

The proposed calls change on 13 lines in the test body, beginning at line 181 with `EXPECT_TRUE(isHexDigit('0'));` → `EXPECT_TRUE(isHexDigitChar('0'));`. The report counts 13 string markers. The reader has 1,861 indeterminate rows. Each has identical source and image digests. The remaining R3 group is `unaccounted substitution/row-unresolved` on 15 satisfaction keys. The reader’s first listed indeterminate row follows.

```json
{
  "kind": "derived_indeterminate",
  "key": "592af5ec7b2e0c1c71a3c3b9c7d10666e44dbcccf7f4a3331a91e2f59a47bf38",
  "file": "",
  "pre": "798363ebb6ea6712d8dd6132d792946fb91d34e3a9b05cb0e401fd9101b1c14a",
  "post": "798363ebb6ea6712d8dd6132d792946fb91d34e3a9b05cb0e401fd9101b1c14a",
  "name": "<substitution unkeyed default_arg>",
  "where": null
}
```

## `clang::isASCII` → `isASCIIChar`

Exit 1, `not_verified`. Changed 0 files on disk. Wall 229.08 s, peak 9.70 GiB.

```text
edit 26 in 3 file(s); shared 4; most observers 17; nested 0
verify: verified 0, unchanged 87, mismatch 17, not_parsed 0, unverifiable 0, never_parsed 0, failed 0
tier not_accepted: strict 87, by_outcome 16, not_accepted 1
decided by records: 16, of which fresh_name: 16 readers, 93259 keys
agreement: stale 0, unused rules 0
spellings: passed 22, failed 0
residue: dependent 0, not_compiled 1, not_planned 0; mentions 0
renamed 26 places; 0 written unjudged; 1 left
```

Strict 87 (87 unchanged), other outcome 0, fresh name 16 (93,259 keys), refused 1.

First residue places, including mentions, in report order

- `place src/clang/unittests/Basic/CharInfoTest.cpp:42:20: made_operand, left`

The counts above describe the proposed image. The write was refused and no file changed.


### Refusal in CharInfoTest.cpp

In `CharInfoTest.cpp:42:20`, `TEST(CharInfoTest, isASCII) {` uses the old spelling as a GoogleTest test name. The proposed edit leaves that argument untouched. N1, N2 and N3 all hold. The separate records check fails.

```text
records fails: a macro makes a string of the name: isASCII at src/clang/unittests/Basic/CharInfoTest.cpp:42:20
note: stringised argument changed src/clang/unittests/Basic/CharInfoTest.cpp CharInfoTest_isASCII_Test::TestBody() (8)
```

Preprocessor finding from the verification record, with the file relative to the stand-in root

```json
{"state": "fails", "why": "a macro makes a string of the name", "name": "isASCII", "file": "src/clang/unittests/Basic/CharInfoTest.cpp", "line": 42, "column": 20}
```

The proposed calls change on 8 lines in the test body, beginning at line 43 with `EXPECT_TRUE(isASCII('\0'));` → `EXPECT_TRUE(isASCIIChar('\0'));`. The report counts 8 string markers. The reader has 1,861 indeterminate rows. Each has identical source and image digests. The remaining R3 group is `unaccounted substitution/row-unresolved` on 15 satisfaction keys. The reader’s first listed indeterminate row follows.

```json
{
  "kind": "derived_indeterminate",
  "key": "592af5ec7b2e0c1c71a3c3b9c7d10666e44dbcccf7f4a3331a91e2f59a47bf38",
  "file": "",
  "pre": "798363ebb6ea6712d8dd6132d792946fb91d34e3a9b05cb0e401fd9101b1c14a",
  "post": "798363ebb6ea6712d8dd6132d792946fb91d34e3a9b05cb0e401fd9101b1c14a",
  "name": "<substitution unkeyed default_arg>",
  "where": null
}
```
