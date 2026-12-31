all of clang rerun, 1236 units (6 left out: did not parse), 64 CPUs, tool 422e609c399f: first judgment reached y at minute 100.5; ended by itself y (exit 1, stop conflicts); list y: 16227 items, 877 roots, conflicts 48, gaps 16179 (spelling 15621, proof 557), readers accepted 69, refused 4, image not parsed 1163; plan rounds before the judgment 2; top process peak 15.3 GiB (the tool's figure); all processes peak 77.7 GiB (sampled)

# The second pass over all of clang: a judgment and a list

**Yes: with these cures one pass reaches its first judgment and writes its list.** The judgment ran from minute 100.5 to 123.5, the list was written at minute 126.3, and the pass ended by itself at minute 127.0. The first pass (`wide/all/REPORT.md`, "the old run") was refused at its first image, at minute 129.

**The list is mostly about images that do not parse.** That is 1,163 of 1,236 readers (94 %), so for them it shows the first obstacles and not what would come after. Few causes block most readers. By my reading the largest are `SourceLocation`, which stays while its operators move (up to 862 readers); `clang::Type`, which stays while the alias `dyn_cast` moves (808); and four names that `llvm` has already (`isASCII` 517, `TargetOptions` 470, `CallingConv` 105, `format` 72). A fifth such name, `Module`, is behind nearly every proof item.

Every figure is from **one run**. Minutes count from the start of `slip migrate run`. Nothing was repeated, resolved or cured.

## Labels

x86_64 (AMD EPYC 9555P, 64 CPUs), container of 109 GiB; LLVM and clang 19.1.7 with `three-headers.patch`; `-std=gnu++23`; GCC 13, the front end reads libstdc++ 13 (`front_end_reads<13, 20250514>`); clang level 22 (no command names another); `clang` -> `llvm`, destination **full**; all of clang selected, 189 owned folders.

- Tool: `422e609c399f3b18a0e422af444c9e42a41e8983`, front end `a98f67119ddb`, profile `release`. The old run had tool `8c674a68006b`, so every comparison is also between two versions of the tool.
- Set-up, not in the figures: tool 3.5 minutes, stand-in 4.2, survey by `slip parse` 6.1.
- **12 units more than the old run (1,236 against 1,224).** The front end now refuses 6 units instead of 18: three in `lib/Interpreter` and `IncrementalCompilerBuilderTest.cpp` (`sizeof` of an incomplete type in `unique_ptr.h`), and two in `tools/clang-fuzzer` (`uint8_t`). `analysis/result.txt` names them. One more entry of the database is a second copy of a unit.
- **Flags dropped: `--closed-world` and `--max-rounds 12`.** The tool has neither any more. The others are as before: `--placement-assumptions --judged-control --judge-rounds 1 --outcome-digest only --unlisted-readonly --memory 72G`, an empty steps file, no `-j`. The stop by SIGTERM was set to minute 165 and not needed.
- Afterwards no process of the tool was left, the job slots showed `over` 0 and `lost` 0, and the kernel had killed nothing.

## (b) Every step

| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 664 | 1,236 | 33.0 | 2.8 | 64 | 33 | 0.0 | 665 | 33.4 | 29 | 1.00 |
| survey, read | 11.1 | 32 | 1,236 | - | - | - | 543 | 11.1 | 32 | - | 540 | 1.01 |
| survey, placements: discover | 11.6 | 176 | 1,236 | 8.7 | 2.7 | 64 | 853 | 11.7 | 176 | 8.8 | 843 | 1.00 |
| survey, placements: check | 14.6 | 172 | 1,236 | 8.5 | 2.7 | 64 | 949 | 14.6 | 170 | 8.5 | 938 | 1.01 |
| survey, placements: rediscover | 17.4 | 28 | 176 | 7.5 | 2.2 | 64 | 957 | 17.4 | 28 | 7.4 | 946 | 1.02 |
| survey, with placements | 17.9 | 576 | 1,236 | 28.1 | 2.9 | 64 | 962 | 17.9 | 571 | 28.0 | 951 | 1.01 |
| fold 1 | 27.5 | 23 | 1,236 | - | - | - | 1197 | 27.4 | 23 | - | 1180 | 1.01 |
| plan, placements: discover | 27.9 | 261 | 1,236 | 12.8 | 2.5 | 64 | 1603 | 27.8 | 283 | 14.0 | 1534 | 0.92 |
| plan, placements: check | 32.2 | 170 | 1,236 | 8.5 | 2.7 | 64 | 1789 | 32.5 | 168 | 8.4 | 1705 | 1.01 |
| plan, placements: rediscover | 35.1 | 58 | 286 | 11.1 | 2.6 | 64 | 1818 | 35.3 | 66 | 11.9 | 1734 | 0.88 |
| plan 1 | 36.0 | 716 | 1,236 | 34.6 | 2.8 | 64 | 1818 | 36.4 | 720 | 35.0 | 1735 | 0.99 |
| plan 1, read | 48.0 | 238 | 1,236 | - | - | - | 2603 | 48.4 | 252 | - | 3015 | 0.94 |
| reduce 1 | 51.9 | 208 | 1,236 | - | - | 40 | 3295 | 52.6 | 210 | - | 3747 | 0.99 |
| plain map | 55.4 | 437 | 1,236 | 15.6 | 3.2 | 53 | 3295 | 56.1 | 436 | 15.2 | 3747 | 1.00 |
| plain map, read 1 | 62.7 | 54 | 1,236 | - | - | - | 3335 | 63.4 | 62 | - | 3747 | 0.88 |
| fold 2 | 63.6 | 24 | 1,236 | - | - | - | 3252 | 64.4 | 25 | - | 3681 | 0.96 |
| plan, placements: discover | 64.0 | 270 | 1,236 | 13.4 | 2.7 | 64 | 3252 | 64.8 | 282 | 13.9 | 3681 | 0.96 |
| plan, placements: check | 68.5 | 166 | 1,236 | 8.2 | 2.5 | 64 | 3252 | 69.5 | 166 | 8.3 | 3681 | 1.00 |
| plan, placements: rediscover | 71.3 | 66 | 290 | 11.5 | 2.4 | 64 | 3252 | 72.3 | 69 | 11.5 | 3681 | 0.95 |
| plan 2 | 72.4 | 718 | 1,236 | 34.5 | 2.8 | 64 | 3252 | 73.5 | 717 | 34.6 | 3681 | 1.00 |
| plan 2, read | 84.3 | 245 | 1,236 | - | - | - | 3252 | 85.4 | 250 | - | 3681 | 0.98 |
| reduce 2 | 88.4 | 212 | 1,236 | - | - | - | 3421 | 89.6 | 205 | - | 3877 | 1.03 |
| plain map, read 2 | 92.0 | 54 | 1,236 | - | - | - | 3460 | 93.0 | 57 | - | 3877 | 0.96 |
| definition sets, re-read 1 | 92.9 | 17 | 12 | 11.3 | 1.5 | 12 | 3461 | 124.5 | 255 | 11.5 | 3898 | 0.07 |
| image 1 | 93.2 | 443 | 235,190 | - | - | - | 6372 | 128.8 | 10 | - | 5487 | 44.28 |
| judgment 1 | 100.5 | 1378 | 1,236 | 18.6 | 4.7 | 33 | 6372 | - | - | - | - | - |
| judgment 1, read | 123.5 | 35 | 1,236 | - | - | - | 7978 | - | - | - | - | - |
| compiled comparison 1 | 124.1 | 37 | 0 | - | - | - | 13093 | - | - | - | - | - |
| list 1 | 124.7 | 98 | - | - | - | - | 13105 | - | - | - | - | - |
| publication | 126.3 | 41 | - | - | - | - | 12519 | 128.9 | 7 | - | 5487 | 5.80 |

- **Steps that both runs have take the same time**, within about 12 %. The exceptions are the re-read of definition sets (12 units in 17 s, against 858 in 255 s), the image (the old one was refused after 10 s) and the publication (41 s against 7 s).
- **Two plan rounds instead of three.** That saved about 30 minutes, which the first image, the judgment and the list then used.
- **The judgment waited for memory.** 955 starts waited for the budget of 72 GiB, and the workers used 16.7 CPUs on average (22,978 CPU s in 1,378 s).

**Steps the top process does alone: 1,746 s = 29.1 minutes; old 1,709 s = 28.5 minutes.** The sums hold different work: the old one has three plan rounds and no list.

| Step | Times | Wall, s | Largest, s |
|---|---|---|---|
| plan, read | 2 | 482.9 | 245.3 |
| image | 1 | 442.8 | 442.8 |
| reduce | 2 | 420.0 | 211.8 |
| plain map, read | 2 | 108.8 | 54.5 |
| list | 1 | 97.7 | 97.7 |
| fold | 2 | 47.3 | 24.1 |
| publication | 1 | 40.6 | 40.6 |
| compiled comparison | 1 | 37.4 | 37.4 |
| judgment, read | 1 | 34.7 | 34.7 |
| survey, read | 1 | 32.3 | 32.3 |
| compilers | 1 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 |
| steps file | 1 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 |
| all | | 1746 | |

- Per plan round: reading the plans 241 s (old 257), `reduce` 210 s (old 210), reading the map 54 s (old 60). This part is as slow as before.
- New at this size: `image 1` took 442.8 s for 235,190 edits. The log gives only the time and memory, so I cannot say what it was doing.

**Plan rounds.**

| Before | New pins here | Roots here | Old run |
|---|---|---|---|
| plan 2 | 77 | `AST/ASTFwd.h:17` 74, `UncheckedOptionalAccessModel.cpp:38` 2, `SolverTest.h:17` 1 | 485, of which 473 from `ASTFwd.h:17` |
| plan 3 | no such round | - | 1 (`AST/Attr.h:35`) |

Fold 1: 13,832 movers, 653 stayers. Fold 2: 13,755 movers, 730 stayers (old, last fold: 13,303 and 1,073).

## (c) Did the cures show

- **`Registry.cpp:75`: gone.** No item at the line and none in the file, and the image was built. The file's own image does not parse (`diagnosed` in the log), but no item of the list has its place in this file.
- **`ASTFwd.h:17`: still there, much smaller.** It pins 74 entities (old 473) and is on the list as `opening_not_written`, `stay_not_honoured`, 0 readers.
- **`Attr.h:35`: gone**, neither a pin nor an item. `clang::AttributeCommonInfo` moves in the last plan.
- Three more openings are not written: `AST/Type.h:111` (`stay_not_honoured`, 2 movers), `UncheckedOptionalAccessModel.cpp:38` (`unkeyed_unit`, 2) and `SolverTest.h:17` (`stay_not_honoured`, 1).
- **`place_read_two_ways`: 147 items, all roots.** 146 are in the generated `AST/StmtNodes.inc`, one in `Basic/DiagnosticOptions.def`. The ten with most readers are in full in `analysis/listing.md`.
- **Memory kept per judgment: not shown.** This run had one judgment, so nothing could add up.

## (d) The list

The output of `counts.py --summary --conflicts` is in full at the end. It prints 0 movers and 14,485 stayers because a pass that ends with conflicts moves nothing: its 13,755 rows `-:abandoned` are the movers of the last fold. It counts 67 accepted readers where the list counts 69; the first line has the list's figure.

### Items by class and kind

| Items | Roots | Most readers of one item | Label / class / kind |
|---|---|---|---|
| 7702 | 7 | 808 | gap / spelling / sema_undeclared_var_use |
| 2155 | 0 | 91 | gap / spelling / sema_init_conversion_failed |
| 1609 | 2 | 362 | gap / spelling / sema_no_member |
| 712 | 108 | 4 | gap / spelling / parse_expected_namespace_name |
| 613 | 0 | 432 | gap / spelling / sema_unknown_typename |
| 585 | 0 | 160 | gap / spelling / sema_member_def_no_match |
| 417 | 0 | 145 | gap / spelling / parse_expected_unqualified_id |
| 318 | 0 | 117 | gap / spelling / sema_virt_spec_not_virtual |
| 177 | 177 | 3 | gap / proof / Added |
| 177 | 177 | 3 | gap / proof / Removed |
| 177 | 177 | 3 | gap / proof / Changed |
| 147 | 147 | 78 | gap / spelling / place_read_two_ways |
| 143 | 5 | 862 | gap / spelling / sema_invalid_operands |
| 132 | 0 | 88 | gap / spelling / sema_ovl_no_viable_member_function_in_call |
| 112 | 0 | 91 | gap / spelling / sema_ambiguous_reference |
| 104 | 0 | 1 | gap / spelling / sema_assign_incompatible_pointer |
| 90 | 0 | 1 | gap / spelling / sema_expected_class_or_namespace |
| 79 | 0 | 1 | gap / spelling / sema_member_call_without_object |
| 76 | 0 | 1 | gap / spelling / sema_ovl_no_viable_ctor |
| 70 | 0 | 117 | gap / spelling / sema_ovl_no_viable_function_in_call |
| 62 | 0 | 1 | gap / spelling / sema_no_template_named |
| 61 | 0 | 316 | gap / spelling / parse_expected |
| 61 | 0 | 1 | gap / spelling / sema_template_requires_args |
| 42 | 42 | 3 | conflict / collision/binding / denotes_other |
| 27 | 0 | 1 | gap / spelling / sema_init_mem_not_member_or_base |
| 26 | 0 | 21 | gap / spelling / sema_indirection_requires_pointer |
| 26 | 0 | 10 | gap / spelling / sema_no_viable_conversion |
| 25 | 25 | 3 | gap / proof / DerivedChanged |
| 24 | 0 | 10 | gap / spelling / sema_typename_nested_not_found |
| 20 | 0 | 91 | gap / spelling / parse_expected_semi_decl_list |
| 18 | 0 | 1 | gap / spelling / sema_init_not_class |
| 18 | 0 | 1 | gap / spelling / sema_unexpected_typedef_ident |
| 15 | 0 | 2 | gap / spelling / sema_ovl_no_viable_object_call |
| 13 | 0 | 80 | gap / spelling / sema_no_viable_conversion_return |
| 12 | 0 | 80 | gap / spelling / sema_unexpected_namespace_name |
| 12 | 0 | 59 | gap / spelling / sema_not_found_by_two_phase_lookup |
| 11 | 0 | 143 | gap / spelling / sema_no_call_operator |
| 9 | 0 | 167 | gap / spelling / sema_member_decl_no_match |
| 8 | 0 | 80 | gap / spelling / parse_expected_semi_toplevel |
| 7 | 0 | 144 | gap / spelling / sema_static_assert_requirement_failed_msg |
| 7 | 0 | 82 | gap / spelling / parse_expected_member_name |
| 7 | 0 | 1 | gap / spelling / sema_assign_incompatible |
| 7 | 0 | 1 | gap / spelling / sema_auto_var_in_own_initializer |
| 7 | 0 | 1 | gap / spelling / parse_expected_semi_declaration |
| 7 | 0 | 1 | gap / spelling / parse_expected_semi_after_expr |
| 6 | 0 | 1 | gap / spelling / sema_redefinition_different_type |
| 5 | 0 | 117 | gap / spelling / sema_ovl_no_conversion_in_cast |
| 5 | 0 | 88 | gap / spelling / sema_bad_cxx_cast |
| 5 | 0 | 1 | gap / spelling / sema_using_requires_qualname |
| 5 | 0 | 1 | gap / spelling / parse_expected_after |
| 4 | 4 | 0 | gap / spelling / opening_not_written |
| 4 | 0 | 90 | gap / spelling / parse_missing_type_specifier |
| 4 | 0 | 77 | gap / spelling / sema_duplicate_member |
| 4 | 0 | 1 | gap / spelling / sema_init_not_base |
| 4 | 0 | 1 | gap / spelling / sema_member_reference_struct_union |
| 3 | 2 | 517 | conflict / collision/declaration / sema_redefinition |
| 3 | 2 | 105 | conflict / collision/declaration / sema_redefinition_different_kind |
| 3 | 0 | 90 | gap / spelling / sema_virtual_not_member_fn |
| 3 | 0 | 80 | gap / spelling / sema_qualified_param_declarator |
| 3 | 0 | 1 | gap / spelling / parse_expected_lparen_after_type |
| 3 | 0 | 1 | gap / spelling / sema_comparison_distinct_pointers |
| 3 | 0 | 1 | gap / spelling / sema_lvalue_ref_bind_to_unrelated |
| 3 | 0 | 1 | gap / spelling / sema_invalid_unary_operand |
| 2 | 0 | 88 | gap / spelling / parse_template_args_expected_gt |
| 2 | 0 | 81 | gap / spelling / parse_expected_type |
| 2 | 0 | 13 | gap / spelling / sema_special_redeclared |
| 2 | 0 | 1 | gap / spelling / sema_for_range_invalid |
| 2 | 0 | 1 | gap / spelling / sema_dtor_name_undeclared |
| 2 | 0 | 1 | gap / spelling / sema_default_member_init_not_yet_parsed |
| 2 | 0 | 1 | gap / spelling / sema_incompatible_cond_operands |
| 2 | 0 | 1 | gap / spelling / sema_call_not_function |
| 2 | 0 | 1 | gap / spelling / parse_expected_expression |
| 2 | 0 | 1 | gap / spelling / parse_expected_class_name |
| 1 | 1 | 16 | gap / unattributed / error |
| 1 | 1 | 1 | gap / proof / digest_unknown |
| 1 | 0 | 82 | gap / spelling / sema_member_redeclared |
| 1 | 0 | 80 | gap / spelling / sema_abstract_allocation |
| 1 | 0 | 1 | gap / spelling / sema_ovl_no_viable_subscript |
| 1 | 0 | 1 | gap / spelling / sema_redefinition_different_kind |
| 1 | 0 | 1 | gap / spelling / sema_call_too_many_args |
| 1 | 0 | 1 | gap / spelling / sema_friend_not_class_or_fn |
| 1 | 0 | 1 | gap / spelling / sema_reference_to_local_in_enclosing |
| 1 | 0 | 1 | gap / spelling / sema_access_member |

### Why a digest is unknown

| Readers | Rows | Reason |
|---|---|---|
| 1163 | 0 | image: UnitHasErrors |
| 1 | 0 | source: the front end refuses the move of the plan: StayInUnnamedNamespace: `clang::comments::(anonymous namespace)::Commands`, at build/tools/clang/include/clang/AST/CommentCommandInfo.inc:11 |

`digest_table`: `{"accepted": {"equal": 16, "equal_in_core": 0, "different": 0, "unknown": 0}, "undecided": {"equal": 51, "equal_in_core": 0, "different": 0, "unknown": 1}, "refused": {"equal": 5, "equal_in_core": 0, "different": 0, "unknown": 1163}}`

### Refused readers by reason

| Readers | Reason |
|---|---|
| 3 | `the name of clang::Module is bound to llvm::Module`: `Basic/ASTSourceDescriptor.cpp`, `Serialization/PCHContainerOperations.cpp`, `tools/libclang/CIndexer.cpp` |
| 1 | `StayInUnnamedNamespace`: `clang::comments::(anonymous namespace)::Commands`, in `AST/CommentCommandTraits.cpp` |
| 0 | `order of declarations changed` |

- The three `Module` readers carry 556 of the 557 proof items and all 42 `collision/binding` conflicts. So those 598 roots are, by my reading, one cause.
- Zero for `order of declarations changed` says little: only 73 images were parsed.

### The 25 roots that block most readers

Each has one item in full in `analysis/largest-25.json`, and the source lines at its place in `analysis/blocking.md`. "Later errors" are items that the list puts behind the root. **The last column is my reading**, from the item, the source and the side of the entity in the last plan. No cause was tried. Readers overlap between rows, so they must not be added up.

| # | Readers | Later errors | Root | Place | My reading of the cause |
|---|---|---|---|---|---|
| 1 | 862 | 7947 | `sema_invalid_operands`: invalid operands to binary expression ('const SourceLocation' and 'SourceLocation') | `src/clang/include/clang/AST/Decl.h:526` | a class stays and its free operators move: `clang::SourceLocation` stays (`S7`), `operator!=` moves, so argument-dependent lookup no longer finds it |
| 2 | 808 | 4 | `sema_undeclared_var_use`: use of undeclared identifier 'dyn_cast' | `src/clang/include/clang/AST/Type.h:8524` | an alias moves away from code that stays: `clang::Type` stays (`S7`), the using-declaration `clang::dyn_cast` (`LLVM.h:59`) moves, and the staying template body no longer sees the name |
| 3 | 806 | 59 | `sema_invalid_operands`: invalid operands to binary expression ('const clang::SourceLocation' and 'const clang::SourceLocation') | `/usr/include/c++/13/bits/stl_algobase.h:238` | the same cause as root 1, with `operator<`, met inside `std::min` |
| 4 | 707 | 229 | `sema_invalid_operands`: invalid operands to binary expression ('::clang::SourceLocation' and '::clang::SourceLocation') | `src/clang/include/clang/Basic/SourceManager.h:1232` | the same cause as root 1, with `operator==` |
| 5 | 517 | 7 | `sema_redefinition`: redefinition of 'isASCII' | `src/clang/include/clang/Basic/CharInfo.h:41` | a real name clash: `llvm::isASCII(char)` exists already with the same signature (`StringExtras.h:124`) |
| 6 | 470 | 160 | `sema_redefinition`: redefinition of 'TargetOptions' | `src/clang/include/clang/Basic/TargetOptions.h:26` | a real name clash: `llvm::TargetOptions` exists already |
| 7 | 105 | 624 | `sema_redefinition_different_kind`: redefinition of 'CallingConv' as different kind of symbol | `src/clang/include/clang/Basic/Specifiers.h:275` | a real name clash: the enumeration meets the namespace `llvm::CallingConv` |
| 8 | 78 | 614 | `place_read_two_ways`: `clang::Expr` | `build/tools/clang/include/clang/AST/StmtNodes.inc:40` | one macro argument, two texts: `Expr` stays (`S7` dependent to primary); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 9 | 72 | 1 | `sema_redefinition_different_kind`: redefinition of 'format' as different kind of symbol | `src/clang/include/clang/Format/Format.h:33` | a real name clash: the namespace `clang::format` meets the function template `llvm::format` |
| 10 | 59 | 211 | `place_read_two_ways`: `clang::LabelStmt` | `build/tools/clang/include/clang/AST/StmtNodes.inc:34` | one macro argument, two texts: `LabelStmt` stays (`S7` primary to dependent); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 11 | 59 | 0 | `place_read_two_ways`: `clang::AddrLabelExpr` | `build/tools/clang/include/clang/AST/StmtNodes.inc:836` | one macro argument, two texts: `AddrLabelExpr` stays (pin of `ASTFwd.h:17`); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 12 | 58 | 0 | `place_read_two_ways`: `clang::CompoundStmt` | `build/tools/clang/include/clang/AST/StmtNodes.inc:1550` | one macro argument, two texts: `CompoundStmt` stays (`S7` dependent to primary); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 13 | 58 | 0 | `place_read_two_ways`: `clang::StringLiteral` | `build/tools/clang/include/clang/AST/StmtNodes.inc:86` | one macro argument, two texts: `StringLiteral` stays (`S7` dependent to primary); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 14 | 49 | 1319 | `place_read_two_ways`: `clang::WhileStmt` | `build/tools/clang/include/clang/AST/StmtNodes.inc:24` | one macro argument, two texts: `WhileStmt` stays (`S7` primary to dependent); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 15 | 49 | 0 | `place_read_two_ways`: `clang::ArraySubscriptExpr` | `build/tools/clang/include/clang/AST/StmtNodes.inc:812` | one macro argument, two texts: `ArraySubscriptExpr` stays (`S7` primary to dependent); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 16 | 49 | 0 | `place_read_two_ways`: `clang::AtomicExpr` | `build/tools/clang/include/clang/AST/StmtNodes.inc:794` | one macro argument, two texts: `AtomicExpr` stays (`S7` dependent to primary); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 17 | 49 | 0 | `place_read_two_ways`: `clang::AttributedStmt` | `build/tools/clang/include/clang/AST/StmtNodes.inc:866` | one macro argument, two texts: `AttributedStmt` stays (`S7` dependent to primary); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 18 | 49 | 0 | `place_read_two_ways`: `clang::BinaryOperator` | `build/tools/clang/include/clang/AST/StmtNodes.inc:780` | one macro argument, two texts: `BinaryOperator` stays (`S7` primary to dependent); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 19 | 49 | 0 | `place_read_two_ways`: `clang::BreakStmt` | `build/tools/clang/include/clang/AST/StmtNodes.inc:1580` | one macro argument, two texts: `BreakStmt` stays (`S7` primary to dependent); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 20 | 49 | 0 | `place_read_two_ways`: `clang::CXXBoolLiteralExpr` | `build/tools/clang/include/clang/AST/StmtNodes.inc:762` | one macro argument, two texts: `CXXBoolLiteralExpr` stays (`S7` primary to dependent); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 21 | 49 | 0 | `place_read_two_ways`: `clang::CXXConstructExpr` | `build/tools/clang/include/clang/AST/StmtNodes.inc:748` | one macro argument, two texts: `CXXConstructExpr` stays (`S7` dependent to primary); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 22 | 49 | 0 | `place_read_two_ways`: `clang::CXXDefaultArgExpr` | `build/tools/clang/include/clang/AST/StmtNodes.inc:742` | one macro argument, two texts: `CXXDefaultArgExpr` stays (`S7` dependent to primary); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 23 | 49 | 0 | `place_read_two_ways`: `clang::CXXDefaultInitExpr` | `build/tools/clang/include/clang/AST/StmtNodes.inc:736` | one macro argument, two texts: `CXXDefaultInitExpr` stays (`S7` dependent to primary); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 24 | 49 | 0 | `place_read_two_ways`: `clang::CXXDeleteExpr` | `build/tools/clang/include/clang/AST/StmtNodes.inc:730` | one macro argument, two texts: `CXXDeleteExpr` stays (`S7` dependent to primary); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |
| 25 | 49 | 0 | `place_read_two_ways`: `clang::CXXDependentScopeMemberExpr` | `build/tools/clang/include/clang/AST/StmtNodes.inc:724` | one macro argument, two texts: `CXXDependentScopeMemberExpr` stays (`S7` dependent to primary); uses as a type from moved code need `::clang::`, uses that declare it or paste it need the plain name |

**A cause that this table hides, because each root blocks one or two readers:** 116 roots are a `using namespace` line whose namespace no longer exists there, as `using namespace clang::driver;` (62) and `using namespace clang;` (35). 108 say `expected namespace name`, 6 `use of undeclared identifier 'clang'`, 2 `no member named`. My reading: everything the unit saw of that namespace has moved. One more root without a place says the same for 16 readers.

`blocking.md` also looks for the roots of the two section runs. Its row for `clang::format` says 0 because it searches for other words; that clash is root 9 here.

### Images that do not parse

1,163 readers. By first error (the line is counted at the image's offset in the source, so it is near and not exact; the last row is the first cause again, worded with its place):

| Readers | First error | Place (line counted at the image's offset in the source: near, not exact) | One reader |
|---|---|---|---|
| 747 | invalid operands to binary expression ('const SourceLocation' and 'SourceLocation') | `src/clang/include/clang/AST/Decl.h:540` | `src/clang/lib/StaticAnalyzer/Checkers/MoveChecker.cpp` |
| 145 | invalid operands to binary expression ('::clang::SourceLocation' and '::clang::SourceLocation') | `src/clang/include/clang/Basic/SourceManager.h:1258` | `src/clang/unittests/AST/CommentTextTest.cpp` |
| 45 | redefinition of 'TargetOptions' | `src/clang/include/clang/Basic/TargetOptions.h:26` | `src/clang/lib/Lex/LiteralSupport.cpp` |
| 36 | redefinition of 'format' as different kind of symbol | `src/clang/include/clang/Format/Format.h:33` | `src/clang/unittests/Format/MacroCallReconstructorTest.cpp` |
| 30 | redefinition of 'CallingConv' as different kind of symbol | `src/llvm/include/llvm/IR/CallingConv.h:21` | `src/clang/lib/CodeGen/CGExprAgg.cpp` |
| 14 | redefinition of 'CallingConv' as different kind of symbol | `src/clang/include/clang/Basic/Specifiers.h:275` | `src/clang/lib/CodeGen/CGStmtOpenMP.cpp` |
| 4 | redefinition of 'format' as different kind of symbol | `src/llvm/include/llvm/Support/Format.h:125` | `src/clang/tools/clang-format/ClangFormat.cpp` |
| 3 | redefinition of 'isASCII' | `src/llvm/include/llvm/ADT/StringExtras.h:124` | `src/clang/lib/Driver/ToolChains/Clang.cpp` |
| 2 | use of undeclared identifier 'dyn_cast' | `src/clang/include/clang/AST/Type.h:8639` | `src/clang/unittests/Frontend/FixedPointString.cpp` |
| 2 | src/clang/include/clang/AST/Decl.h:526:45: invalid operands to binary expression ('const SourceLocation' and 'SourceLocation') | `-` | `src/clang/lib/Sema/SemaType.cpp` |

### Stayers by reason, from the last fold

| Rule | This run | Old run |
|---|---|---|
| -:abandoned | 13755 | 13303 |
| S6:pin | 77 | 486 |
| S7:dependent_to_primary | 455 | 377 |
| S7:primary_to_dependent | 110 | 115 |
| PhysicalFriend:physical_friend | 85 | 85 |
| S2:member | 3 | 8 |
| S2:declared_only | 0 | 2 |
| all but `-:abandoned` | 730 | 1073 |

Of the 730, 650 follow one class, `clang::IncrementalParser`, through friend lines. It stays because its `.cpp` file is one of the 6 units left out: `analysis/stay-chains.md`.

`S7` together is 565 (old 492), pins 77 (old 486), `S2` 3 (old 10).

## (f) Memory

GiB, from samples every 10 s. The top process at each step's end is in the table of (b).

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 66 | 43.6 | 43.6 | 42.9 | 1.4 | 1.5, 1.4, 1.4, 1.4, 1.3 | 0 |
| survey, read | 11.1 | 3 | 0.0 | 0.5 | 3.0 | 0.0 | - | 0 |
| survey, placements: discover | 11.6 | 18 | 16.1 | 16.6 | 17.2 | 0.6 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.6 | 17 | 14.0 | 14.8 | 15.5 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.4 | 3 | 10.6 | 11.5 | 12.1 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 17.9 | 57 | 46.5 | 47.4 | 47.6 | 1.5 | 1.5, 1.5, 1.5, 1.4, 1.4 | 0 |
| fold 1 | 27.5 | 3 | 0.0 | 1.2 | 3.8 | 0.0 | - | 0 |
| plan, placements: discover | 27.9 | 26 | 26.9 | 28.1 | 28.5 | 1.0 | 1.0, 1.0, 0.9, 0.9, 0.9 | 0 |
| plan, placements: check | 32.2 | 17 | 14.3 | 15.9 | 16.6 | 0.6 | 0.8, 0.6, 0.6, 0.6, 0.6 | 0 |
| plan, placements: rediscover | 35.1 | 6 | 16.8 | 18.5 | 19.0 | 0.8 | 0.8, 0.8, 0.8, 0.8, 0.8 | 0 |
| plan 1 | 36.0 | 72 | 55.1 | 56.9 | 57.3 | 2.3 | 2.5, 2.3, 2.3, 2.3, 2.2 | 0 |
| plan 1, read | 48.0 | 24 | 0.0 | 2.6 | 6.0 | 0.0 | - | 0 |
| reduce 1 | 51.9 | 21 | 2.6 | 5.8 | 7.4 | 0.1 | - | 0 |
| plain map | 55.4 | 44 | 20.1 | 23.3 | 24.8 | 1.1 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| plain map, read 1 | 62.7 | 6 | 0.0 | 3.2 | 6.1 | 0.0 | - | 0 |
| fold 2 | 63.6 | 2 | 0.0 | 3.3 | 6.2 | 0.0 | - | 0 |
| plan, placements: discover | 64.0 | 27 | 23.9 | 27.1 | 27.8 | 1.0 | 1.0, 1.0, 1.0, 0.9, 0.9 | 0 |
| plan, placements: check | 68.5 | 17 | 13.4 | 16.6 | 17.4 | 0.5 | 0.8, 0.6, 0.6, 0.6, 0.6 | 0 |
| plan, placements: rediscover | 71.3 | 6 | 17.4 | 20.6 | 21.4 | 0.8 | 0.8, 0.8, 0.8, 0.8, 0.8 | 0 |
| plan 2 | 72.4 | 72 | 53.2 | 56.4 | 57.0 | 2.3 | 2.5, 2.3, 2.3, 2.3, 2.2 | 0 |
| plan 2, read | 84.3 | 24 | 0.0 | 3.2 | 8.5 | 0.0 | - | 0 |
| reduce 2 | 88.4 | 22 | 0.0 | 3.4 | 8.2 | 0.0 | - | 0 |
| plain map, read 2 | 92.0 | 6 | 0.0 | 3.3 | 8.1 | 0.0 | - | 0 |
| definition sets, re-read 1 | 92.9 | 2 | 3.8 | 7.2 | 11.6 | 0.7 | 0.7, 0.7, 0.6, 0.6, 0.5 | 0 |
| image 1 | 93.2 | 44 | 0.0 | 8.0 | 12.8 | 0.0 | - | 0 |
| judgment 1 | 100.5 | 138 | 71.5 | 77.7 | 86.1 | 4.6 | 4.6, 4.6, 4.6, 4.6, 4.6 | {'killed_memory': 20} |
| judgment 1, read | 123.5 | 3 | 0.0 | 7.2 | 14.4 | 0.0 | - | 0 |
| compiled comparison 1 | 124.1 | 4 | 0.0 | 15.3 | 22.5 | 0.0 | - | 0 |
| list 1 | 124.7 | 10 | 0.0 | 13.3 | 20.5 | 0.0 | - | 0 |
| publication | 126.3 | 4 | 0.0 | 14.8 | 22.2 | 0.0 | - | 0 |

- **Top process: peak 15,701 MiB (15.3 GiB) by the tool**; the old run had 6.9 GiB when it was refused. It is not part of the budget of 72 GiB.
- **Its two largest jumps:** +5,946 MiB at minute 124.5, in `compiled comparison 1`, which the log gives as 0 readers and 37 s; and +3,915 MiB at minute 93.3, when `image 1` began. The highest sample is 15,696 MiB, in that comparison. It rose to 15,161 MiB again in the publication.
- **All processes:** 77.7 GiB, early in the judgment. The container without file cache had 86.1 GiB then.
- **Units started again: 20**, all in the first minute of the judgment, stopped by the tool's own budget. 1.7 worker minutes were lost. No other step started a unit twice.

Starts that waited for the budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| survey, placements: discover | 11.6 | 1 | 0 | 63 to 63 |
| plan, placements: discover | 27.9 | 67 | 22 | 62 to 63 |
| plain map | 55.4 | 845 | 416 | 38 to 53 |
| judgment 1 | 100.5 | 955 | 1349 | 12 to 45 |

## (g) Not measured

- **What lies behind the first errors.** 1,163 images do not parse, so their readers have no digest and no proof. The list will change once the roots are cured; how, is unknown.
- Whether any root is cured by any step. No step was written or tried, and the causes named are readings.
- A second judgment, its time, and whether the top process would grow with it.
- Why reading the plans, `reduce`, the image and the 0-reader comparison cost what they do. No stack was sampled and no profile taken.
- How much time the memory budget cost the judgment.
- The spread between runs: there is one run.
- The 6 units the front end refuses, and any compiler on the result.

## Files

`run.sh`, `survey.sh`: the scripts, changed as said above. `steps.py`, `listing.py`: the tables. `analysis/`: `steps.md`, `listing.md`, `blocking.md`, `largest-25.json` (the 25 roots, one item each), `counts.txt`, `records.md`, `narrow.txt`, `log-steps.txt`, `result.txt`, `stay-chains.md` (which stays drag the others, and the six refused units).

## `counts.py --summary --conflicts`, in full

```
run_stop conflicts                                               1
run rounds                                                       1
plan_1 movers                                                    0
plan_1 stayers                                                   14485
first_plan sites unedited                                        515680
first_plan sites proposed                                        156719
first_plan sites spell_rejected                                  66676
first_plan sites stringized                                      22673
first_plan sites declarator_placement_unknown                    15110
first_plan sites crossing                                        5849
first_plan sites other                                           1128
first_plan sites pasted                                          737
first_plan sites shadow_declined                                 223
first_plan sites found_split                                     189
first_plan sites tag_declares                                    172
first_plan sites uses_disagree                                   127
first_plan sites macro_body                                      108
first_plan sites include_split                                   83
first_plan sites unnamed_view                                    25
first_plan sites linkage_identity                                5
first_plan sites stay_not_honoured                               3
first_plan sites unkeyed_unit                                    3
first_plan sites comment_in_name                                 2
census movers                                                    0
census stayers                                                   14485
census followers                                                 0
census unexplained                                               0
census by_rule -:abandoned                                       13755
census by_rule S7:dependent_to_primary                           455
census by_rule S7:primary_to_dependent                           110
census by_rule PhysicalFriend:physical_friend                    85
census by_rule S6:pin                                            77
census by_rule S2:member                                         3
census by_class hold:unwritten_opening:stay_not_honoured         75
census by_class hold:unwritten_opening:unkeyed_unit              2
emitted_readers readers                                          1236
emitted_readers compared                                         0
emitted_readers no_changed_file                                  12
emitted_readers not_accepted_by_verify                           1166
emitted_readers not_compiled                                     0
emitted_readers undecided                                        1
emitted_readers decided_by_records                               15
emitted_readers accepted_undecided                               52
emitted_readers decided_by_compiler                              0
emitted_readers refused                                          1167
emitted_readers accepted                                         67
unconfirmed_now refused                                          1
unconfirmed_now equal                                            0
unconfirmed_now not_compared                                     0
unconfirmed_now not_compiled                                     0
unconfirmed_now not_confirmed                                    0
unconfirmed_now unchanged                                        0
unconfirmed_now undecided                                        0
run decided_by_records                                           67
run decided_by_compiler_equal_rows                               0
run decided_by_compiler_differing_rows                           0
run not_decided                                                  1167
run decided_by_digest                                            55
run decided_by_digest_over_records                               2
run front_end_reading_only                                       69
run openings_not_written                                         4
digest_table accepted equal                                      16
digest_table accepted equal_in_core                              0
digest_table accepted different                                  0
digest_table accepted unknown                                    0
digest_table undecided equal                                     51
digest_table undecided equal_in_core                             0
digest_table undecided different                                 0
digest_table undecided unknown                                   1
digest_table refused equal                                       5
digest_table refused equal_in_core                               0
digest_table refused different                                   0
digest_table refused unknown                                     1163
decided_by_digest_as equal                                       57
decided_by_digest_as equal_in_core name_text                     0
decided_by_digest_as equal_in_core spelled_text                  0
refused_over_records readers                                     0
records_accept_digest_unknown readers                            0
digest_equal_but_refused readers                                 3
accepted_spelled_text readers                                    0
accepted_spelled_text rows                                       0
run round                                                        1
judged_control stop budget_exhausted                             1
judged_control forward_stop budget                               1
judged_control judgments                                         1
judged_control unpublished                                       1
judged_control stays                                             0
judged_control holds                                             1
judged_control hold by_state not_cleared                         1
judged_control hold unwritten_opening:stay_not_honoured          75
judged_control hold unwritten_opening:unkeyed_unit               2
judged_control hold origin opening                               4
phase survey wall_ms                                             1648817
phase survey peak_rss_mib                                        1582
phase plan wall_ms                                               5928714
phase plan peak_rss_mib                                          2564
phase apply wall_ms                                              15939
phase apply peak_rss_mib                                         0
phase coordinator wall_ms                                        7595135
phase coordinator peak_rss_mib                                   15700
conflicts items                                                  16227
conflicts root                                                   877
conflicts later_error                                            15350
conflicts label gap                                              16179
conflicts label conflict                                         48
conflicts class spelling                                         15621
conflicts class proof                                            557
conflicts class collision/binding                                42
conflicts class collision/declaration                            6
conflicts class unattributed                                     1
conflicts kind sema_undeclared_var_use                           7702
conflicts kind other                                             5373
conflicts kind sema_no_member                                    1609
conflicts kind sema_unknown_typename                             613
conflicts kind Added                                             177
conflicts kind Changed                                           177
conflicts kind Removed                                           177
conflicts kind sema_ambiguous_reference                          112
conflicts kind sema_ovl_no_viable_ctor                           76
conflicts kind sema_ovl_no_viable_function_in_call               70
conflicts kind denotes_other                                     42
conflicts kind DerivedChanged                                    25
conflicts kind sema_typename_nested_not_found                    24
conflicts kind sema_not_found_by_two_phase_lookup                12
conflicts kind sema_unexpected_namespace_name                    12
conflicts kind sema_static_assert_requirement_failed_msg         7
conflicts kind sema_redefinition_different_type                  6
conflicts kind opening_not_written                               4
conflicts kind sema_redefinition_different_kind                  4
conflicts kind sema_redefinition                                 3
conflicts kind digest_unknown                                    1
conflicts kind error                                             1
conflicts state open                                             16227
conflicts root_label gap                                         831
conflicts root_label conflict                                    46
conflicts root_class proof                                       557
conflicts root_class spelling                                    273
conflicts root_class collision/binding                           42
conflicts root_class collision/declaration                       4
conflicts root_class unattributed                                1
conflicts readers total                                          1236
conflicts readers accepted                                       69
conflicts readers not_parsed                                     1163
conflicts readers refused                                        4
conflicts readers no_verdict                                     0
conflicts blocked_readers_distinct                               1167
conflicts blocked_readers_summed_over_items                      304045
conflicts decided_by_records                                     67
conflicts decided_by_compiler_equal_rows                         0
conflicts decided_by_compiler_differing_rows                     0
conflicts not_decided                                            1167
conflicts decided_by_digest                                      55
conflicts decided_by_digest_over_records                         2
conflicts proposed_movers                                        13755
conflicts declared_stays                                         0
conflicts look_past_plans                                        0
conflicts tool_gaps                                              0
conflicts ready_step_workaround stay                             8221
conflicts ready_step stay                                        48
conflicts ready_step rename                                      45
conflicts without_ready_step                                     7958
```
