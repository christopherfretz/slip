UNLANDED PROOF BRANCH, PARTS UNREVIEWED, HOLDS BY HAND POLICY, SOURCE PREPARED BY HAND AT 27 PLACES.
Slip ef30820c010c628a406b3b08d430cc90fa709721, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
Proof head 735c2fd66b14 plus WP-875, WP-876 and WP-877, digest scheme 26.
Run 5c uses the same empty branch of LLVM_PREFERRED_TYPE as run 4.

# Run 5c preparation and guard

I copied the source and build trees from [run 5b](../run-5b/NOTES.md)
and kept the same policy on the same 62 owned entities. Moving the
tree changed the identities of three policy keys in the anonymous
namespace in OpenCLOptions.h. I stopped that survey before judgment
and translated the three keys using the matching declaration order
in the byte-identical header. The names are OpenCLVersionID,
encodeOpenCLVersion and isOpenCLVersionContainedInMask. All other
policy keys matched unchanged.

## Source changes

The first trial used five edits, two plain names and the three macro
bodies below. All three macro edits qualify the prefix outside the
paste. The ALIAS macro calls its argument TOK. The other two call
it NAME. J2 cleared IdentifierTable.cpp but still had 14 ambiguous
places in DependencyDirectivesScanner.cpp and seven in
DiagnosticTest.cpp. A g++ 13 syntax check without an error limit
on a scratch copy of the J2 image also found the occurrence at
DependencyDirectivesScanner.cpp:620. I qualified those 22 places,
including the stringized argument at DiagnosticTest.cpp:125.
The spelling in that assertion is now part of the prepared baseline.

The table lists the places where a fully qualified spelling was
supplied by hand. The scanner and test import both clang and llvm.
Each row is one occurrence. The two at line 547 are distinct.

| File and line | Original | Prepared | Class |
|---|---|---|---|
| lib/Basic/IdentifierTable.cpp:298 | `tok::kw_ ## NAME` | `::clang::tok::kw_ ## NAME` | Macro body |
| lib/Basic/IdentifierTable.cpp:301 | `tok::kw_ ## TOK` | `::clang::tok::kw_ ## TOK` | Macro body |
| lib/Basic/IdentifierTable.cpp:336 | `tok::kw_##NAME` | `::clang::tok::kw_##NAME` | Macro body |
| lib/Lex/DependencyDirectivesScanner.cpp:127 | `tok::TokenKind` | `::clang::tok::TokenKind` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:500 | `tok::eof` | `::clang::tok::eof` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:503 | `diag::err_dep_source_scanner_missing_semi_after_at_import` | `::clang::diag::err_dep_source_scanner_missing_semi_after_at_import` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:504 | `tok::semi` | `::clang::tok::semi` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:513 | `diag::err_dep_source_scanner_unexpected_tokens_at_import` | `::clang::diag::err_dep_source_scanner_unexpected_tokens_at_import` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:547 | `tok::eod` | `::clang::tok::eod` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:547 | `tok::eof` | `::clang::tok::eof` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:580 | `tok::raw_identifier` | `::clang::tok::raw_identifier` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:581 | `tok::eod` | `::clang::tok::eod` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:606 | `tok::TokenKind` | `::clang::tok::TokenKind` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:619 | `tok::isStringLiteral` | `::clang::tok::isStringLiteral` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:620 | `tok::eod` | `::clang::tok::eod` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:697 | `tok::l_paren` | `::clang::tok::l_paren` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:702 | `tok::r_paren` | `::clang::tok::r_paren` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:866 | `tok::hashhash` | `::clang::tok::hashhash` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:916 | `tok::eod` | `::clang::tok::eod` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:41 | `diag::err_target_unknown_triple` | `::clang::diag::err_target_unknown_triple` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:44 | `diag::err_cannot_open_file` | `::clang::diag::err_cannot_open_file` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:48 | `diag::warn_mt_message` | `::clang::diag::warn_mt_message` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:69 | `diag::err_cannot_open_file` | `::clang::diag::err_cannot_open_file` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:73 | `diag::warn_mt_message` | `::clang::diag::warn_mt_message` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:116 | `diag::err_cannot_open_file` | `::clang::diag::err_cannot_open_file` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:125 | `diag::err_cannot_open_file` | `::clang::diag::err_cannot_open_file` | Stringized argument |
| unittests/Basic/DiagnosticTest.cpp:148 | `diag::pp_hash_warning` | `::clang::diag::pp_hash_warning` | Plain name under two directives |

I rebuilt the three touched files with the build's g++ 13 commands,
recreated the archives, linked BasicTests and compared the listing
and per-test outcomes against the original reference. Both prepared
versions matched, with 81 passes, three skips and zero failures.
The scratch J2 image also passed syntax checking for all three
files after the additional qualifications.

## Memory admission and monitoring

The old admission check included active file cache in used memory.
It declined a launch before starting the migration. The revised
preflight reads the pool's cgroup counters and computes

```
free = memory.max - memory.stat[anon] - 2 GiB
admit if free >= 9 GiB
```

The check reserves 2 GiB for other costs and lets the kernel reclaim
file cache. It admitted the next trial with 14,649,114,624 bytes
available after that reserve. The four workers, 9 GiB tool budget
and runtime guard remain unchanged. The guard samples every minute.
It stops the run after two consecutive readings of
`memory.current - memory.stat[inactive_file]` above 14 GiB or an
increase in `memory.events[oom_kill]`.
