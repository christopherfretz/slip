# Why verify did not accept 33 commands (LLVM `llvm` -> `mason`, 2026-12-20)

## The run

- Slip main 5f962edfd, Kiln pin a956d292a, aarch64.
- The kept store is
  `$SLIP_BUILD_ROOT/corpus/llvm/migrate/llvm-mason-2387101-1797785368473862054/`.
  It was not modified.
- Result: 19 verified, 335 by outcome, 11 unchanged, 33 not accepted, wrong 0.
  Clang builds, links and passes 1339/1339 tests.
- Sources used:
  - `verify-report.json` (`not_verified` minus `verified_by_outcome`);
  - the per-observer verify shards
    (`verify-store/shards/c132d03f…/verify.1/<observer>.shard`, dumped with
    `slip dump`): their `verdict.findings`, `causes` and `blame` sections;
  - `slip units --key-fields` on the plan, to turn keys into names;
  - `final.patch`;
  - the LLVM and libstdc++ sources.
- Scratch work is in `$SLIP_BUILD_ROOT/scratch/notacc/`: shard dumps,
  `findings.txt`, `vs/units-*.txt` and `lookup.py`.

## (c) Real differences: none found

No command shows a changed callee, type, value or chosen specialization.
Every not-waived record in the 33 commands is one of the following:
- a using-directive whose nomination changed while Kiln's witness list is
  exact and clear;
- a failed or discarded substitution attempt, or the evidence digest of a
  substitution containing one;
- an `undeclared_local` unit that is equal on both sides.

**One record remains unexplained and is the first thing to settle.**
- Command: JSONTest.cpp.
- Record: `std::__remove_cv_t::<operands>`, key `0218946f96ce`, type_traits:311.
- It is determinate, `derived_changed` on both sides (pre `02bd75631b`,
  post `afccf0f67f`), and has no attempt reason.
- It is the operand unit of an alias template whose specialisations in this
  TU include `__remove_cv_t<char[N]>` for 13 values of N.
- The patch requalifies names inside `EXPECT_EQ(...)` arguments, which gtest
  stringizes. So the most likely cause is the stringized-literal `char[N]`
  family (cause D), not a real difference. This is not proven.
- What would decide it: a field-level diff of that unit, pre against post.
  No existing tool prints a unit's rows from the store. `slip units --fields
  --post-image` needs the post-image tree, and this run applied it as an
  overlay that `units` does not take.

## The 33 commands

Each command is listed with the not-waived records that decide it. "pre-only"
means the key has a unit only in the pre-image.

| # | Command | Cause | Deciding records |
|---|---|---|---|
| 1 | lib/Support/CommandLine.cpp | A | removed `<using_directive llvm>` e7352a69 @CommandLine.cpp:47; added `<using_directive llvm (the part the rule moves)>` ce872665 "does not name `mason`" |
| 2 | lib/IR/DebugInfo.cpp | A | same pair @DebugInfo.cpp:43 |
| 3 | lib/IR/Function.cpp | A | same pair @Function.cpp:75 |
| 4 | lib/TargetParser/Host.cpp | A | same pair @Unix/Host.inc:28 |
| 5 | lib/Remarks/BitstreamRemarkParser.cpp | A | same pair @:21 |
| 6 | lib/Remarks/YAMLRemarkParser.cpp | A | same pair @:21 |
| 7 | lib/Support/Signals.cpp | A | same pair @:41 |
| 8 | lib/TargetParser/AArch64TargetParser.cpp | A | same pair @:25 |
| 9 | lib/Support/ScaledNumber.cpp | A | same pair @:19 |
| 10 | lib/BinaryFormat/MsgPackDocumentYAML.cpp | A | same pair @:16 |
| 11 | lib/Support/Program.cpp | A | same pair @:17 |
| 12 | lib/Remarks/RemarkSerializer.cpp | A | same pair @:17 |
| 13 | unittests/Support/KnownBitsTest.cpp | A | pair b588ce3c / 461ea5de @KnownBitsTest.h:20 (`namespace { using namespace llvm;`) |
| 14 | unittests/Support/FormatVariadicTest.cpp | B | 2× `llvm::operator<<<std::basic_ostream<char>&, llvm::X>` deduction (raw_ostream.h:426), pre-only, `outer/unproven`; outer `StreamPrinter::PrintValue<X,void>` deduction 3e12c887 / 5c05ed10 indeterminate, digests differ (R4) |
| 15 | unittests/Support/AddressRangeTest.cpp | B | 3de3e324 `operator<<<…, llvm::AddressRange>` pre-only `outer/unproven`; outer 3b9655a2 `PrintValue<llvm::AddressRange>` differs |
| 16 | unittests/Support/Casting.cpp | B | 5431f5bc / a39ec7b0 / ee2edd4a (`base`, `derived`, `foo`) pre-only `outer/unproven`; outers 0bc0fc9c / 14d5aa54 / a06ce2c0 differ |
| 17 | unittests/Support/SpecialCaseListTest.cpp | B | 1 attempt (`SpecialCaseList`), `outer/unproven`; its PrintValue outer differs |
| 18 | unittests/Support/LineIteratorTest.cpp | B | 1 attempt (`line_iterator`), same shape |
| 19 | unittests/Support/raw_socket_stream_test.cpp | B | 1 attempt (`ListeningSocket`), same shape |
| 20 | unittests/Support/xxhashTest.cpp | B | 1 attempt (`XXH128_hash_t`), same shape |
| 21 | unittests/Support/TimerTest.cpp | B | 1 attempt (`TimeRecord`), same shape |
| 22 | unittests/Support/LockFileManagerTest.cpp | B | R4 only: 698f651e `FindFirstPrinter<…>` match for `<llvm::LockFileManager::LockFileState, …>` (gtest-printers.h), pre 775afb1d / post 59db0314 |
| 23 | unittests/Support/UnicodeTest.cpp | B | R4 only: cd7fc616 `FindFirstPrinter` match for `llvm::(anonymous enum for ConversionResult)`, pre 062d509d / post ab2b6921 |
| 24 | lib/IR/Operator.cpp | B | R4 only: 8acf48ab alias `std::__optional_ne_t<llvm::ConstantRange, std::nullopt_t>` (`<optional>`), pre f56cd62a / post 275af5f2 |
| 25 | lib/IR/AsmWriter.cpp | E | 5231de47 `BitmaskEnumDetail::operator|<llvm::ValueInfo::Flags>` deduction (BitmaskEnum.h:151) pre-only `place/no-holder-unit`; 90298cfd `is_bitmask_enum<ValueInfo::Flags, void>` match (BitmaskEnum.h:102) pre-only `outer/unproven` |
| 26 | lib/IR/Module.cpp | E | same 2 keys |
| 27 | lib/IR/ModuleSummaryIndex.cpp | E | same 2 keys |
| 28 | lib/IR/Value.cpp | G | 14 keys `undeclared_local` (R2), all equal pre/post: `hasNItems<Value::use_iterator_impl<const Use>, bool(*)(const Use&)>` and `hasNItemsOrMore<…>`: `<default_argument 3>`, `function`, `resolved`, `operands` units of the closure `::local(?)::__invoke` / `operator bool(*)(const Use&)()` (STLExtras.h) |
| 29 | lib/IR/BasicBlock.cpp | G | 18 keys, same shape: `hasNItems` / `hasNItemsOrMore<PredIterator<const BasicBlock, …>, bool(*)(const BasicBlock* const&)>` |
| 30 | lib/Support/JSON.cpp | F | 358554a6 `std::__detail::__or_fn(int)<is_integral<unsigned char>, is_floating_point<unsigned char>>` deduction (type_traits:175) pre-only `holder/differs` |
| 31 | unittests/Support/JSONTest.cpp | F | 80c61570 `__and_fn(int)<is_arithmetic<__normal_iterator<pair<const char*,const char*>*,…>>, …>` (type_traits:182) pre-only `holder/differs`; 0218946f `std::__remove_cv_t::<operands>` determinate, differs (see section (c)) |
| 32 | unittests/Support/MemoryBufferTest.cpp | D | 8c5476e8 `llvm::operator<<<llvm::raw_svector_ostream&, char[58]>` pre-only and 0971fc06 `<mason::raw_svector_ostream&, char[66]>` post-only, both `place/no-holder-unit` (raw_ostream.h:426) |
| 33 | unittests/Support/YAMLIOTest.cpp | H | 4 keys: `llvm_gtest::StreamSwitch<T, decltype(declval<raw_ostream&>() << ConvertibleTo<const T&>())>` match for `yaml::Hex8/16/32/64` (raw-ostream.h:66), `derived_changed` on both sides, `place/incomplete` |

Waived records that appear beside these (for example, the pre-only
`operator<<<testing::Message, std::string>` bd7a6c71 in 21 observers, which
WP-299 waives) decide nothing.

## Causes, by mechanism

| Cause | Class | Commands | Standalone | Cumulative (order below) |
|---|---|---|---|---|
| A. Dropped using-directive nomination that Kiln witnesses as clear | (a) verify rule; migrate alternative | 13 | 13 | 13 |
| B. ADL candidate lost inside an outer SFINAE substitution whose evidence digest differs | (b) Kiln record + (a) R4 / WP-391 | 11 | 11 | 24 |
| E. Lost attempt whose holder is an unwalked inline member body | (d), leaning (a) | 3 | 3 | 27 |
| G. Closure of a lambda in an instantiated default argument is `undeclared_local` | (b) | 2 | 2 | 29 |
| F. Lost attempt with `holder/differs` (plus 0218946f) | (d) | 2 | 2* | 31 |
| D. Stringized argument changes a `char[N]` bound; holder is a lambda without a unit | (a) | 1 | 1 | 32 |
| H. Lost attempt inside a partial match that Kiln marks `PLACE_INCOMPLETE` | (b) | 1 | 1 | 33 |

\* F's JSONTest also needs 0218946f settled. That record is probably cause D's
mechanism (stringized `EXPECT_EQ` arguments).

The causes do not overlap: every command has exactly one cause, so the
standalone counts add up.

### A. Dropped using-directive nomination (13)

**Mechanism.**
- In these TUs, the image keeps the pre-image `using namespace llvm;`, which
  now nominates only the stayers' `llvm`. Each mover reached through it is
  requalified per use (`::mason::errs()`, `::mason::cl::desc`, …). In the
  other 317 TUs, the directive became the pair
  `using namespace llvm; using namespace ::mason;`.
- The directive's key changes with its reading, so verify sees `removed` plus
  `added`.
- These findings are never waived: verify.md step 5 R1, the dropped
  nomination of WP-255.

**Evidence that no lookup changed.**
- Each of the 13 shards has `verify.findings.nominations 2` and
  `nominations_clear 2`. Kiln's witness list for the post-image directive is
  exact, and no witness reaches a moved declaration.
- No other not-waived record exists in these TUs. Every requalified use is
  compared by its own units, and those units are equal.

**Class (a): verify rule gap.**
- The nearest by-outcome rule is R1 together with the WP-255 counts.
  `nominations_clear` already proves the case, but it feeds only the
  publication gate.
- Proposed rule: a dropped-nomination pair counted in `nominations_clear` is
  accepted at the by-outcome tier when every other finding of the command
  passes R1–R5.
- This uses no names or files, only Kiln's witness record, and every lookup is
  still compared by its own units.
- `nomination_gap.*` and `nominations_witnessed` stay not accepted.

**Alternative (migrate side): write the pair in the fallback.**
- The spec says verify never waives a dropped nomination because "the edit
  that keeps it always exists".
- It is undetermined which U1 branch produced these TUs (`refuse_visibility`,
  the per-use fallback, or a judge-refuted pair). The per-file basis parts
  are not Slip containers, and no decoder exists for them.
- KnownBitsTest records `directive_visibility_unknown`.
- `m4.rq.judge.pair_fallback` is 0 for the run.
- Several of these TUs also write `using namespace cl;` / `sys::` after the
  directive. A pair could therefore be ambiguous where a namespace exists on
  both sides, which may be why the pair was not written.
- Both routes are listed. The verify rule does not depend on that unknown.

### B. ADL candidate lost inside an outer substitution (11)

**Mechanism.**
- A type X used as a gtest printer argument moves to `mason`.
- `llvm::operator<<(OStream&&, const T&)` (raw_ostream.h:426) stays in `llvm`.
- gtest's `StreamPrinter::PrintValue` return type
  `decltype((void)(*os << ::llvm_gtest::printable(value)))` performs ADL on X.
  - Pre: ADL reached `llvm`, attempted the operator with
    `<std::basic_ostream<char>&, llvm::X>`, and failed it (OStream is a
    reference; enable_if fails).
  - Post: ADL reaches `mason` only, so the attempt is gone.
- Overload resolution selects the same function on both sides.

**What fails.**
- WP-345/391 accept the lost attempt only if its outer key
  (`subst:<PrintValue deduction>`) is the same or itself proven.
- The outer key is indeterminate (`unaccounted substitution/unaccounted`), and
  its evidence digest contains the attempt, so it differs. R4 then fails, and
  the attempt is `outer/unproven`.
- LockFileManagerTest, UnicodeTest (`FindFirstPrinter` partial matches) and
  Operator (`std::__optional_ne_t<ConstantRange, nullopt_t>`, ADL for
  `ConstantRange != nullopt`) are the same mechanism, visible only as an R4
  digest difference on the outer key.

**Class (b), plus an (a) part.**
- Kiln: an outer substitution's record mixes what it produced (deduced
  arguments, chosen partial specialisation, success or failure, the
  selections made inside it) with the set of candidates it attempted. Kiln
  should record the outcome separately as its own record, with the attempts
  listed under it.
- Verify (WP-391/R4): compare the outcome record exactly, and prove each
  one-sided attempt by WP-345, instead of requiring the evidence multisets to
  be equal.
- Every selection and type stays compared.

**Examples.**
- FormatVariadicTest: `PrintValue<llvm::AlignStyle>` 3e12c887 (pre d8d74514,
  post de8add95). Its lost attempt is
  `operator<<<std::basic_ostream<char>&, llvm::AlignStyle>`.
- Casting: `base`, `derived` and `foo`, with three attempts and three outers.
- Operator.cpp: `__optional_ne_t<llvm::ConstantRange, std::nullopt_t>` alias,
  R4 only.

Repro (not run): `lost-adl-in-sfinae.cpp`.

### E. BitmaskEnum attempt held by an inline member the walk does not digest (3)

**Mechanism.**
- `ValueInfo::Flags` moves to `mason`. `BitmaskEnumDetail::operator|`
  (BitmaskEnum.h:151) stays in `llvm`.
- Expressions such as `ReadOnly | WriteOnly` and
  `RefAndFlags.getInt() | ReadOnly` are in inline members of `ValueInfo`
  (ModuleSummaryIndex.h:219, 222, 229, 233).
- Pre: ADL reached `llvm::BitmaskEnumDetail` and attempted `operator|<Flags>`.
  The attempt failed, because `is_bitmask_enum<Flags>` does not match
  (90298cfd, the attempt's outer). The built-in `|` was chosen.
- Post: no attempt.

**What fails.**
- `place/no-holder-unit`: `slip_digest::attempts::units_of(enclosing)` finds
  no written unit.
- In these TUs, `getAccessSpecifier`, `isValidAccessSpecifier`,
  `setReadOnly` and `setWriteOnly` appear in `slip units` as `function
  declared`, not `derived`, which suggests their bodies are not walked there.
- The match 90298cfd then fails as `outer/unproven`, because its outer is
  5231de47. One fix settles both keys.

**Class (d), leaning (a).**
- What would decide it: the attempt place's `enclosing` DeclId, and whether
  the walk writes a unit for it under `by_entity`.
- If the holder is an inline member whose body the walk does not digest in
  this TU, then the attempt sits in text that verify does not compare anyway.
  The rule should treat it the same as the body: excluded here, and compared
  in the TUs that walk the body.
- That needs a spec decision, not a waiver.

Repro (not run): `bitmask-unwalked-inline.cpp`.

### G. Lambda closure in an instantiated default argument is `undeclared_local` (2)

**Mechanism.**
- `llvm::hasNItems(It, It, unsigned, Pred = [](...) { return true; })` and
  `hasNItemsOrMore` (STLExtras.h) are instantiated. The closure's members
  (`__invoke`, the conversion to function pointer, their definition and
  exception specification units) and the `<default_argument 3>` unit carry
  `undeclared_local`.
- Every key is equal on both sides. R2 refuses the command because the kinds
  are `function`, `resolved`, `operands` and `default_argument`, not kind 34,
  and the cause is not in W1.

**Class (b).**
- Kiln should declare the closure type of a lambda in an instantiated default
  argument with a stable key, so that its units are determinate.
- Do not add a verify waiver: the units are indeterminate, so equal digests
  prove nothing.

Repro (not run): `lambda-default-arg.cpp`.

### F. Lost attempt with `holder/differs` (2)

- JSON.cpp:
  - The attempt is `__or_fn<is_integral<unsigned char>, …>`. Its outers are the
    `json::Value::Value<unsigned char>` deductions dde64f0f / f04d7d1f, which
    are pre-only and waived.
  - The holder's units differ, but the holder has no finding of its own in the
    shard.
- JSONTest: the attempt is `__and_fn<…>`. The command also has 0218946f
  (section (c)).

**Class (d).**
- What would decide it: the holder key and its pre/post units.
  `slip_verify::compare` blame records only the reason, not the holder.
- A holder that differs but has no finding was probably accepted by a step-5
  rule other than step 2r: the outcome tier, or a stringized or changed-string
  holder. `equal` in `compare.rs` counts only step-2r `accepted` pairs as
  settled. If so, this is an (a) gap: the attempt proof should treat a holder
  accepted by any comparing rule as the same.
- Reporting fix (Slip): name the holder key in the blame record.

### D. Stringized argument grows a `char[N]` bound (1)

**Mechanism.**
- In MemoryBufferTest, `ASSERT_NO_ERROR(sys::fs::closeFile(*File))` became
  `::llvm::sys::fs::closeFile`. The macro's `#x ": did not return…"` literal
  grows from `char[58]` to `char[66]`.
- The failed attempt `operator<<<…, char[58]>` becomes `<…, char[66]>`.
- The spec (WP-345) anticipates exactly this case and proves it by holder
  equality.

**What fails.**
- The place's holder is the lambda in `make_scope_exit([&] { … })` in the
  test body, which has no unit of its own: `place/no-holder-unit`.

**Class (a).**
- `units_of` should project a block-scope holder (a closure's call operator)
  to the unit that contains its text, just as members project to their unit.
- No new Kiln fact is needed if the closure's owner is in the AST.

Repro (not run): `stringized-bound.cpp`.

### H. Partial match with incomplete places (1)

**Mechanism.**
- YAMLIOTest: `StreamSwitch<yaml::HexN, decltype(declval<raw_ostream&>() <<
  ConvertibleTo<const HexN&>())>`. `yaml::Hex*` moves with `llvm::yaml`'s
  `operator<<(Output&, T&)` templates.
- The match key is on both sides with different digests. Kiln marks the
  attempt places `PLACE_INCOMPLETE`, so no proof runs.

**Class (b).**
- Kiln should complete the attempt places for a selection inside a
  `decltype` in a partial specialisation's template argument.
- With cause B's outcome record, the match result could be compared directly.

## Cross-check against work in flight

- **Pending default-argument pair (WP-486, in the local integration only):**
  - It compares deferred default positions before waiving their sole finding.
  - It does not cover G: G's defaults are used and instantiated, the keys are
    equal, and the cause is `undeclared_local`, not a pending default.
- **`kiln/spec-row-miss` (operator-> chain, R2 stage 2):** no record of the 33
  carries it.
- **Ownership merge/split:** the run has 9 more unverified verdicts with reason
  `ownership`. None of them is among the 33.
- **Declared site rules (Rule S):** no declared-site finding among the 33.
- **Written-reference holders from Kiln's text owner (WP-484):**
  - This changes migrate's relocation holders (`relocate/holds.rs`), and only
    resolves prototype parameters.
  - Verify's attempt holders come from `slip_digest/src/attempts.rs`
    (`enclosing`, redecls, `described_template`).
  - So it covers neither D (a lambda in a test body) nor E (an unwalked inline
    member).

## Recommended order

1. A, verify rule: 13 commands.
2. B, Kiln outcome record plus the verify R4/WP-391 change: 11 (24).
3. E, decide the unwalked-holder rule: 3 (27).
4. G, Kiln closure declaration: 2 (29).
5. F, report the holder key, then decide: 2 (31).
6. D, project a block-scope holder: 1 (32).
7. H, Kiln places: 1 (33).

None of these adds a plan-time refusal, a per-name or per-file rule, or Slip
emulation of C++. Every selection, type and value stays compared.

## Verified by running, inferred by reading

**Run:**
- `slip dump` of the 33 verify shards and of `basis.8`.
- `slip units --key-fields` (m5276d) on 11 TUs, which mapped every deciding
  key to its name.

**Attempted and failed:** a one-TU `slip verify` rerun on a copy of the
verify store.
- It is impossible now: the run's worktree (`kiln/resource/include`) was
  checked out to a later revision after the run ("pre-image … changed since
  the map phase").

**Inferred by reading:**
- mechanisms, from source and spec;
- that every selection is unchanged (supported by the absence of other
  findings and by the 1339/1339 test pass);
- the "declared, not walked" reading for E;
- the F holder hypothesis;
- the D holder;
- the 0218946f stringized hypothesis.

**Not run:** the repro programs in this directory.
