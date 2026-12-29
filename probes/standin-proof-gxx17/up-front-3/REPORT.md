# Why the stand-in needs compiled comparison

UP-FRONT PASS TOOL (`proof/run7` `00b31e18e13c`, UNLANDED AND IN REWORK), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++17` and `-std=gnu++23`, aarch64, level 22, closed world, engine, `-DNDEBUG`, collisions held by hand.

**Of the 96 readers that needed compiled code at GNU++23, 80 needed it at GNU++17 too.** The only class unique to GNU++23 was `r3 satisfaction` with `unaccounted substitution/row-unresolved`. It touched all 96 compiler decisions and all three refusals. The 16 readers blocked only by that class were exactly the 16 that GNU++17 accepted by outcome.

| Standard | Proposed | Accepted | By records | By compiled comparison | Refused | Wall seconds | Sampled pool peak |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| GNU++17 | 857/861 | 102/104 | 21 | 81 | 2 | 717.81 | 12.39 GiB |
| GNU++23 | 857/861 | 101/104 | 5 | 96 | 3 | 938.54 | 10.73 GiB |

## Which readers needed compiled code

The 16 readers that switched to records under GNU++17 were `CharInfo.cpp`, `CharInfoTest.cpp`, `Cuda.cpp`, `DarwinSDKInfo.cpp`, `DarwinSDKInfoTest.cpp`, `FileSystemStatCache.cpp`, `LangStandards.cpp`, `MakeSupport.cpp`, `RISCVVIntrinsicUtils.cpp`, `SanitizerSpecialCaseList.cpp`, `Sanitizers.cpp`, `SanitizersTest.cpp`, `Stack.cpp`, `TargetID.cpp`, `Version.cpp`, and `XRayInstr.cpp`.

All 80 shared readers had differences in what lookup could find (`sets_only`). The 81st GNU++17 compiler decision was `SourceManagerTest.cpp`, which GNU++23 refused. That one reader explains the difference of one in each shared class below. The columns count readers accepted by compiled comparison, with the intersection in the last column.

| Rule | Kind | Cause | GNU++17 | GNU++23 | Both |
| --- | --- | --- | --- | --- | --- |
| `r1` | `added` | `added` | 53 | 52 | 52 |
| `r1` | `changed` | `changed` | 81 | 80 | 80 |
| `r1` | `derived_changed` | `derived_changed` | 2 | 1 | 1 |
| `r1` | `removed` | `removed` | 53 | 52 | 52 |
| `r3` | `satisfaction` | `unaccounted substitution/row-unresolved` | 0 | 96 | 0 |
| `r4` | `alias` | `unaccounted substitution/unaccounted` | 21 | 20 | 20 |
| `r4` | `deduction` | `unaccounted substitution/unaccounted` | 2 | 1 | 1 |
| `r4` | `partial_match` | `unaccounted substitution/unaccounted` | 2 | 1 | 1 |

Including refusals, each of the seven shared classes touched exactly the same readers under both standards. I checked the set of classes for each of the 104 readers after excluding satisfaction. The number of keys within a class can still differ. See the [class comparison](comparison.tsv) and [reader decisions](decisions.tsv). This comparison measures these two language modes with libstdc++ 13. It does not identify the first standard that introduces a difference.

The following tables count unwaived keys among the readers accepted by compiled comparison. “Only class” counts readers that a records decision for that class alone would clear. Each greedy table starts with zero of those readers cleared.

## GNU++23

[Pass 1](../up-front-1/REPORT.md) proposed 857 of 861 names. Three readers verified strictly and two by outcome. Compiled comparison decided 96 more. The other three were refused. `FileEntryTest.cpp` and `FileManagerTest.cpp` had one and two `found_differs` rows respectively despite equal code. `SourceManagerTest.cpp` had a register exchange in the emitted body. None of the 96 compiler decisions had a nonzero `found_differs`.

**Satisfaction is the only class that would free any of the 96 by itself.** It would free 16. All 61 [rename keys](../up-front-2/rename-rows.tsv) recur among the 74 satisfaction keys. Every one of the 96 readers has at least one of those 61. For 15 readers they cover every unwaived key. The sixteenth, `SanitizersTest.cpp`, also needs `std::__allocator_like<char[1]>`. The remaining 80 readers all have `sets_only` differences too.

The 96 readers also contain 184 one-sided deduction occurrences in 23 readers. Those are present in `differing_rows` and absent from `not_waived`. The one unwaived `r4 deduction` in this group is two-sided.

| Rule | Kind | Cause | Keys | Occurrences | Readers | Only class |
| --- | --- | --- | --- | --- | --- | --- |
| `r3` | `satisfaction` | `unaccounted substitution/row-unresolved` | 74 | 3092 | 96 | 16 |
| `r1` | `changed` | `changed` | 281 | 7106 | 80 | 0 |
| `r1` | `added` | `added` | 5 | 106 | 52 | 0 |
| `r1` | `removed` | `removed` | 5 | 106 | 52 | 0 |
| `r4` | `alias` | `unaccounted substitution/unaccounted` | 3 | 38 | 20 | 0 |
| `r1` | `derived_changed` | `derived_changed` | 1 | 1 | 1 | 0 |
| `r4` | `deduction` | `unaccounted substitution/unaccounted` | 1 | 1 | 1 | 0 |
| `r4` | `partial_match` | `unaccounted substitution/unaccounted` | 1 | 1 | 1 | 0 |

| Step | Class | Additional | Cumulative | Remaining |
| --- | --- | --- | --- | --- |
| 1 | `r3 satisfaction` | 16 | 16 | 80 |
| 2 | `r1 changed` | 27 | 43 | 53 |
| 3 | `r4 alias` | 1 | 44 | 52 |
| 4 | `r1 added` | 0 | 44 | 52 |
| 5 | `r1 removed` | 51 | 95 | 1 |
| 6 | `r1 derived_changed` | 0 | 95 | 1 |
| 7 | `r4 deduction` | 0 | 95 | 1 |
| 8 | `r4 partial_match` | 1 | 96 | 0 |

[readers](g23-readers.tsv), [classes](g23-classes.tsv), [greedy](g23-greedy.tsv), [keys](g23-keys.tsv).

## GNU++17

Five readers verified strictly and 16 by outcome. **Only `r1 changed` would free any readers on its own, 27 of 81.** All 81 need a decision on what lookup could find. After that and the alias and paired assertion decisions, just `DiagnosticTest.cpp` and `SourceManagerTest.cpp` remain.

The two refusals were `FileEntryTest.cpp` and `FileManagerTest.cpp`. The compiled code was equal. Verify reported that a template may have found something different in one row and two rows respectively (`verify.relaxed.found_differs`). This count was zero for every other reader.

The pass exited 0 after one plan and two judgments at `budget_exhausted`. It used 2,665.23 user and 102.52 system CPU seconds. Both passes measured the shared 16 GiB pool once a minute using current memory less inactive file cache. The peaks include other pool use. The checks of all 318 originals matched before and after. The numbers describe proposals, with no patch published.

| Rule | Kind | Cause | Keys | Occurrences | Readers | Only class |
| --- | --- | --- | --- | --- | --- | --- |
| `r1` | `changed` | `changed` | 282 | 7372 | 81 | 27 |
| `r1` | `added` | `added` | 5 | 108 | 53 | 0 |
| `r1` | `removed` | `removed` | 5 | 108 | 53 | 0 |
| `r4` | `alias` | `unaccounted substitution/unaccounted` | 3 | 39 | 21 | 0 |
| `r1` | `derived_changed` | `derived_changed` | 1 | 2 | 2 | 0 |
| `r4` | `deduction` | `unaccounted substitution/unaccounted` | 1 | 2 | 2 | 0 |
| `r4` | `partial_match` | `unaccounted substitution/unaccounted` | 1 | 2 | 2 | 0 |

| Step | Class | Additional | Cumulative | Remaining |
| --- | --- | --- | --- | --- |
| 1 | `r1 changed` | 27 | 27 | 54 |
| 2 | `r4 alias` | 1 | 28 | 53 |
| 3 | `r1 added` | 0 | 28 | 53 |
| 4 | `r1 removed` | 51 | 79 | 2 |
| 5 | `r1 derived_changed` | 0 | 79 | 2 |
| 6 | `r4 deduction` | 0 | 79 | 2 |
| 7 | `r4 partial_match` | 2 | 81 | 0 |

[readers](g17-readers.tsv), [classes](g17-classes.tsv), [greedy](g17-greedy.tsv), [keys](g17-keys.tsv).

## Counting rules

I matched the control overlay in each summary to the corresponding verify round in its store. Each pass uses one plan with two judgments, the initial proposal and its trial of local spelling changes. Only the final control counts here. Both passes use the [same four stays](../up-front-1/pass1.policy), placement assumptions, judged control, four workers, a 9 GiB engine budget and the same G++ 13 wrapper. The GNU++17 pass used a fresh store and the retained GNU++17 database. Replacing the 104 occurrences of `-std=gnu++17` with `-std=gnu++23` reproduced the earlier database byte for byte. I read the saved GNU++23 judgments without rerunning them.

“Records” includes both strict verification and acceptance by outcome (`vbo` in the reader tables). “Compiler” means the comparison decided acceptance. A reader can be compiled even when the records decide it. “Refused” counts separately. The reader tables show the initial verify result before compiled comparison. Reader names uniquely identify the same 104 inputs across runs.

For each reader I joined `verdict.findings` to `causes.findings` by finding index. I checked every rule, kind, cause and count against that reader’s `causes.not_waived`. The key tables list the distinct keys with reader numbers and one reported place and name per key. One occurrence means one reader and key. The class tables give the compiler decisions first and then all 104 readers, including refusals. The examples use reported places from the source where available and otherwise the image.

- `r1 changed` counts match `verify.relaxed.sets_only` per reader. These differences concern what lookup could find. The separate `found_differs` counter concerns what lookup may actually have found. It overlaps the findings and does not supply another disjoint class.
- `r1 added` and `r1 removed` each count a side of a paired assertion. The `differing_rows` list counts the pair once. Cleared using-directive pairs do not appear in the unwaived totals.
- `r3 satisfaction` has equal source and image digests but a cause the outcome rule does not waive. `r4` covers the two-sided indeterminate substitutions with unequal digests. One-sided attempts that the tier excuses are shown separately in the reader tables. Counting every differing or indeterminate row as a blocker would include waived keys.

The greedy estimate removes the class that would clear the most remaining readers at each step. Ties favor the class touching more remaining readers and then lexical order of the rule, kind and cause. A zero gain means a second class still blocks every reader affected. This estimate assumes a sound records decision for every key in each chosen class and holds the other findings fixed. It measures coverage, not the safety of waiving a rule.

## Three GNU++17 examples

I used `slip units --fields --diff` against the stored control overlay at verify round `9223372036854775809`, and joined candidate keys to the plan’s `slip units --fields` listing. All four finding streams matched their stored digests. The keys below are prefixes from [the GNU++17 table](g17-keys.tsv). The namespace on an image candidate is its spelling after the proposed move.

### A lookup gained one candidate and the instantiated operation stayed the same

`IdentifierTable.cpp` had 42 unwaived keys, all `r1 changed` and `sets_only`. In `llvm::DenseMapBase::initEmpty()` (key `80eae61fef`), verify marks `DenseMap.h:424:15`, the `B` in `&B->getFirst()`. The changed lookup is unary `operator&` at column 14.

- Source had no candidate in this set.
- Image added just `llvm::operator&(llvm::DiagnosticLevelMask, llvm::DiagnosticLevelMask)` (source key `5f41bac990` in `clang`). The set at byte 2449 is the only change to this pattern’s stream.

The reader has one resolved definition of this member, for the map from `unsigned int` to `clang::DiagnosticMapping` (image `llvm::DiagnosticMapping`). The per-specialization definition key `93de4973bc` has identical bytes and digest `85b69e1399d0…` on both sides. Fields 443–449 record a built-in unary address-of returning `unsigned int *`, so there is no selected overload entity for `&`. Field 482 selects `llvm::detail::DenseMapPair<unsigned int, clang::DiagnosticMapping>::getFirst()` on the source and its `llvm::DiagnosticMapping` counterpart on the image, both reference key `4f4371872f`. This establishes equality for that instantiation in this reader.

### Two keys describe one assertion

`M68k.cpp` gains clearance at the `removed` step. Both `removed` key `5eb277221a` and `added` key `b361e2e0b7` name `llvm::PointerIntPairInfo::<static_assert>` at `PointerIntPair.h:169:3`. The written comparison is `PtrTraits::NumLowBitsAvailable < std::numeric_limits<uintptr_t>::digits`.

Both sides list `llvm::operator<(llvm::StringRef, llvm::StringRef)` and `llvm::operator<(long, const llvm::APSInt &)`. The image additionally lists five `llvm::operator<` templates. With `C<T>` standing for `llvm::CustomizableOptional<T>`, their parameter lists are

- `(std::nullopt_t, const C<T> &)`
- `(const C<T> &, const C<U> &)`
- `(const C<T> &, const T &)`
- `(const C<T> &, std::nullopt_t)`
- `(const T &, const C<T> &)`

The candidate count goes from 2 to 7 at byte 277. Everything else in the two streams matches. Slip’s `assertion_pair` pairs the old and new member at the same class site. It checks uniqueness within that class, equal relaxed digests and operand records, and differences confined to lookup sets. The two names and locations alone would not establish that. This pair counts twice in `not_waived` and once in `differing_rows`.

### An alias attempt lost an associated namespace

In `M68k.cpp`, key `22debb2718` is the failed substitution of `llvm::HashBuilder<llvm::hashbuilder_detail::HashCodeHasher, llvm::endianness::little>::HasAddHashT<const clang::FileEntry *>` at `HashBuilder.h:208:9`. Its written call is `addHash(std::declval<HashBuilder &>(), std::declval<T &>())` on line 209. The image uses `const llvm::FileEntry *`.

Neither attempt lists a candidate route or a selected entity for `addHash`. Both resolve the two `std::declval` calls to the same respective keys after mapping. The only byte difference starts at 431 in the associated namespaces for argument-dependent lookup. Let `H` denote `llvm::hashbuilder_detail::HashCodeHasher`.

| Namespace | Source associations | Image associations |
| --- | --- | --- |
| `llvm::hashbuilder_detail` | `H` | `H` |
| `clang` | `clang::FileEntry` | absent |
| `llvm` | `llvm::HashBuilderBase<H>`, `llvm::HashBuilder<H, llvm::endianness::little>` | both plus `llvm::FileEntry` |

The four associated classes keep the same mapped keys. The namespace count falls from three to two. These are lookup inputs, with no successful `addHash` binding on either side.

## One GNU++23 finding per class

**`r1` · `added`**<br>
`added` at `PointerIntPair.h:169:3`<br>
`llvm::PointerIntPairInfo::<static_assert>`

**`r1` · `changed`**<br>
`changed` at `raw_ostream.h:789:12`<br>
`template <class, class> llvm::raw_ostream & llvm::operator<<(llvm::raw_ostream &, const std::optional<type-parameter-0-0> &)`

**`r1` · `derived_changed`**<br>
`derived_changed` at `raw_ostream.h:426:1`<br>
`bindings in deduction of template <class, class> typename enable_if<!std::is_reference_v<OStream> && std::is_base_of_v<raw_ostream, OStream>, type-parameter-0-0 &&>::type llvm::operator<<(type-parameter-0-0 &&, const type-parameter-0-1 &)<std::basic_ostream<char> &, llvm::SourceLocation>`

**`r1` · `removed`**<br>
`removed` at `PointerIntPair.h:172:3`<br>
`llvm::PointerIntPairInfo::<static_assert>`

**`r3` · `satisfaction`**<br>
`derived_indeterminate` at `iterator_concepts.h:260:15`<br>
`bindings in the satisfaction of std::__detail::__has_member_element_type<std::_Bit_iterator>`

**`r4` · `alias`**<br>
`derived_indeterminate` at `HashBuilder.h:208:9`<br>
`bindings in alias llvm::HashBuilder<llvm::hashbuilder_detail::HashCodeHasher, llvm::endianness::little>::HasAddHashT<const clang::FileEntry *>`

**`r4` · `deduction`**<br>
`derived_indeterminate` at `gtest-printers.h:233:15`<br>
`bindings in deduction of template <class, class> decltype((void)(*os << ::llvm_gtest::printable(value))) testing::internal::internal_stream_operator_without_lexical_name_lookup::StreamPrinter::PrintValue(const type-parameter-0-0 &, std::basic_ostream<char> *)<clang::SourceLocation, void>`

**`r4` · `partial_match`**<br>
`derived_indeterminate` at `raw-ostream.h:66:8`<br>
`bindings in the match of llvm_gtest::StreamSwitch<type-parameter-0-0, decltype((void)(std::declval<llvm::raw_ostream &>() << ConvertibleTo<const T &>()))> for <clang::SourceLocation, void>`
