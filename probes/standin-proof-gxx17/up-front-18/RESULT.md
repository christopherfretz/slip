run F: tool 838d128543571fcf32442e85165f62bda7e8b864 Kiln 9ff5db4ae9a2e1cc2280c3a4a60a330142689449 UNREVIEWED; gnu++23, g++ 13.3 / libstdc++ 13, full destination, closed world, --outcome-digest only, --spelling-query ask, no compiler asked; proposed 857 of 861; readers accepted 99 of 104; published n; records x digest (equal / equal in core / different / unknown): accepted 5/0/0/0, undecided 94/5/0/0, refused 0/0/0/0; decided by the records alone 0, by the digest 99, by a compiler 0; conflicts 0, gaps 284 (284 roots); wall 901.73 s, peak memory 10.51 GiB; 2 judgments, 1 asked, 1 list, 0 refused, 0 failed

## Run F — UNREVIEWED

**Only one name was asked about in 208 reader images.** The first judgment
refuted `SrcMgr` in `using namespace SrcMgr;` at
`src/clang/lib/Basic/SourceManager.cpp:47`. This was a diagnosed image.
The [complete list of asked names](asked.tsv) gives its physical image line
and zero-based byte offset. Its role was `UsingDirective`, its class was
`Plain` and its calibration was `Skipped/Unresolved`.

| Candidate in order | decided | glues | several_scopes | proved | via | adl |
|---|---|---|---|---|---|---|
| `llvm::SrcMgr` | Binds | No | NotComputed | Entity | Direct | Same |
| `::llvm::SrcMgr` | Binds | No | NotComputed | Entity | Direct | Same |

Both candidates bind, including the first. Neither was undecided
(`Undecided/LocalScope` 0, `Undecided/View` 0). Neither glues to adjacent
text (`Yes` 0, `NotChecked` 0). Both have `replaced` 0 and `as_written` false.
The second judgment had `using namespace ::llvm::SrcMgr;` in both E and F.
The query records answers without applying them.

### One round, two judgments, one judgment with a refuted name

| Judgment | Reader images | Refuted names | Asked | Lists | Unanswered in diagnosed images | Refuted ladder sites |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 104 | 1 | 1 | 1 | 46,618 | 78 diagnostic |
| 2 | 104 | 0 | 0 | 0 | 0 | 0 |

The 46,618 obligations had no recorded answer and no diagnostic inside
the name. The tool could not tell whether those names were refuted.
The 78 diagnostic sites are a separate count from the spelling queries.

[The complete spelling_query block](spelling_query.json) includes the
clean and diagnosed image counts. No clean image had a query. There
were no refusals, failed queries, failed images, macro-only refutations,
macro arguments or selections at instantiation. All four reasons for
leaving a refuted name unasked were zero (`no_row`, `no_declaration`,
`several_declarations`, `set_key`). The candidate counts above come from
the stored answers. The summary counts lists and binding candidates by name.

### Comparison with [UNREVIEWED Run E](../up-front-17/RESULT.md)

| Measurement | E | F | F minus E |
|---|---:|---:|---:|
| Wall seconds | 903.15 | 901.73 | −1.41 |
| CPU seconds including children | 3,525.18 | 3,519.07 | −6.11 |
| Sampled pool peak, GiB | 12.38 | 10.51 | −1.88 |
| Readers accepted | 101 | 99 | −2 |
| Proof gaps, all roots | 282 | 284 | +2 |

Differences use unrounded samples. Pool memory was sampled once per
minute as current use less inactive file pages. The database, owned files,
four stays, compiler wrapper, four slots and 9 GiB budget matched E.
The command added only `--spelling-query ask` after accounting for work
directories. F used a fresh store. Neither run asked for compiler comparison.

The tool changed too. F pins a different Kiln revision and lacks E's
WP-982 stringized-text rule and WP-979 override of records. **This pair
cannot isolate the cost of asking.** In both judgments all 265 overlay
file paths and post-image content IDs matched E. All 104 final records
verdicts, differing-record counts and stored outcome digests matched.

Both runs proposed 857 moves, parsed all 104 readers and ended with
exit 1 (`conflicts`) and no patch. F kept all 282 gap IDs from E and
added one `digest_different` item each for `CharInfoTest.cpp` and
`DarwinSDKInfoTest.cpp`. E accepted their 16 and 7 stringized-text rows.
F refused those two along with `DiagnosticTest.cpp`, `SarifTest.cpp` and
`SourceManagerTest.cpp`. All five were undecided by records and equal
in core. The other 99 readers were accepted by equal digest in both runs.
