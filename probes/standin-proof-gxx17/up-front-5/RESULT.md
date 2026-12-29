digest: 33 equal, 3 equal in core, 12 different, 56 unknown of 104; compiled comparison: 103 equal, 1 different; agree 33, digest equal where compiled differs 0

machine: aarch64, 15 CPUs visible, model unreported, 16 GiB shared pool, Debian 13.

# Stand-in with a populated destination

All counts and linked tables refer to this stand-in, reduced from real code.
Clang Basic into full LLVM, level 22, closed world, GNU++23, `-DNDEBUG`,
g++ 13.3.0 and libstdc++ 13 (both Debian 13.3.0-16), aarch64.
Slip `67f253347a8c5e4feaeb904c6aeaa3dfc150dd56` (UNLANDED, unreviewed),
Kiln `b00f5e0dafa784e8a35620e4c373fff995343a5c`. The comparison
uses `--outcome-digest first --cross-check-compiled`. The reference
is [the earlier run of the same stand-in](../up-front-1/REPORT.md).

**26 of the 96 readers previously decided by compiled code are now decided
by the digest.** The digest also accepts the five previously decided by
records and two prior refusals, `FileEntryTest.cpp` and `FileManagerTest.cpp`.
That gives `decided_by_digest = 33`. All 104 still went through the compiler
for this cross-check. The one reader where the compiler disagreed with
the proposed move had an unknown digest.

## What each judge saw

Agreement on the first line means equal/equal or different/different.
Equal in core and unknown are outside that count. Neither equal nor equal
in core coincided with a compiled difference.

| Digest | Compiled equal | Compiled different | Records accept | Records undecided | Records refuse |
|---|---:|---:|---:|---:|---:|
| Equal | 33 | 0 | 5 | 28 | 0 |
| Equal in core | 3 | 0 | 0 | 3 | 0 |
| Different | 12 | 0 | 0 | 12 | 0 |
| Unknown | 55 | 1 | 0 | 56 | 0 |

The next table groups readers by whether the digest alone would accept them.

| Digest | Compiled equal | Compiled different | Records accept | Other records |
|---|---:|---:|---:|---:|
| Equal | 33 | 0 | 5 | 28 |
| Other | 70 | 1 | 0 | 99 |

[Reader results](readers.tsv) join the previous decision by unique main
filename. Digest and compiler results refer to the same second judgment,
overlay `98de7e46d45178a2ca4fb794e83c81ff105605cd64264e243a996551f125db13`.
The records columns come from the run's `digest_table`, before the digest
acts. The final partition is 33 by records including the digest, 70 by
compiler (5 with equal undecided rows, 65 with differing rows), 1 refused.
Of the 33, three had no undecided rows. The comparison accepted changes
to 284 printed macro argument texts across three readers.

## Unknowns

The source map was refused in 45 readers. These refusals have no row,
entity location or row count. [The reader table](readers.tsv) gives the
first diagnostic with both names for every named refusal.

| Map result at `b00f5e0dafa7` | Readers | First pair or reader |
|---|---:|---|
| DestinationCollision Redundant | 44 | `clang::operator~` and `llvm::operator~` in every case |
| DestinationCollision Clash | 0 | None |
| DestinationAmbiguous | 1 | `SourceManager.cpp`, no names returned |

For example, `AArch64.cpp` reports the redundant pair. A source example
of the imports is `src/clang/include/clang/Basic/BitmaskEnum.h:21`.

```cpp
namespace clang {
  LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE();
}
```

The macro at `llvm/ADT/BitmaskEnum.h:83–84` imports
`::llvm::BitmaskEnumDetail::operator~`. LLVM invokes it at line 189.
The diagnostic itself gives no location. No collision named a template
or function parameter, so the conditional run at `540db45a` did not apply.
The initial judgment had 15 redundant pairs of the same names and 72
`UnitHasErrors` results. The image can end the check before the source map
is asked. No such unit error remained after the spelling trial.

The other 11 unknown readers had live unknown rows. Counts here cover all
104 readers, including unknown rows in units judged different. A reader
can appear in more than one row.

| Live row reason | Rows | Readers |
|---|---:|---:|
| `RefersToUnkeyable(Unsupported)` | 12 | 11 |
| `NotCovered(type as written)` | 5 | 4 |

**RefersToUnkeyable(Unsupported)** in `Diagnostic.cpp`. First function row
`clang::SrcMgr::SLocEntry::SLocEntry()` at `src/clang/include/clang/Basic/SourceManager.h:492:3`.

```cpp
 491 | public:
 492 |   SLocEntry() : Offset(), IsExpansion(), File() {}
 493 |
```

**NotCovered(type as written)** in `DarwinSDKInfo.cpp`. First function row
`std::operator<=><const unsigned int &, const unsigned int &, const unsigned int &, const unsigned int &, const unsigned int &, const unsigned int &, const unsigned int &, const unsigned int &>(const std::tuple<const unsigned int &, const unsigned int &, const unsigned int &, const unsigned int &> &, const std::tuple<const unsigned int &, const unsigned int &, const unsigned int &, const unsigned int &> &)` at `/usr/include/c++/13/tuple:1952:5`.

```cpp
1951 |     common_comparison_category_t<__detail::__synth3way_t<_Tps, _Ups>...>
1952 |     operator<=>(const tuple<_Tps...>& __t, const tuple<_Ups...>& __u)
1953 |     {
```

These are the only two live row reasons. The full reason totals include
one unknown row beyond the listing limit in `TokenLexer.cpp`.

## Different digest with equal compiled code

All 12 readers fall in one first-row group, `function / different`.
The front end reports a core difference with no finer reason. The same
verdict can cover a change of row kind. No keyed row was added or removed.
There were 1,128 live differences, 489 listed, all listed ones functions.
[First rows by reader](differences.tsv) gives their full names and keys.

**Moving template with a qualified lookup in its signature** — 0 of 12
first rows. Six first rows are in LLVM headers and six in libstdc++.
None is in a moving header. In the edited C++ headers and sources the
only actual `decltype` expressions found were the two `sizeof` operands
in `Sanitizers.h` at lines 44 and 46. Neither names a qualified function.
No instance of the known signature case was identified. The digest stores
no lookup trace, so there is no example or exhaustive attribution of
unlisted rows to that mechanism.

For example, `HeaderSearch.cpp` has 432 live differences. Its first three
rows follow. Each source location is in an unchanged, read-only header.
The five lines on each side are identical. Text alone cannot identify the
cause of the digest change.

### function `002eec8cba3be1cd4e10f1b69d342ba3` — core

`llvm::SmallString<32>::str() const`

Source at `src/llvm/include/llvm/ADT/SmallString.h:254:27`

```cpp
 252 |
 253 |   /// Explicit conversion to StringRef.
 254 |   [[nodiscard]] StringRef str() const {
 255 |     return StringRef(this->data(), this->size());
 256 |   }
```

Image at the same place

```cpp
 252 |
 253 |   /// Explicit conversion to StringRef.
 254 |   [[nodiscard]] StringRef str() const {
 255 |     return StringRef(this->data(), this->size());
 256 |   }
```

### function `00a9ec23d0641ae3750bf6af1baebe37` — core

`std::_Rb_tree_iterator<std::pair<const std::__cxx11::basic_string<char, std::char_traits<char>, std::allocator<char>>, std::__cxx11::basic_string<char, std::char_traits<char>, std::allocator<char>>>>::operator->() const`

Source at `/usr/include/c++/13/bits/stl_tree.h:281:7`

```cpp
 279 |
 280 |       pointer
 281 |       operator->() const _GLIBCXX_NOEXCEPT
 282 |       { return static_cast<_Link_type> (_M_node)->_M_valptr(); }
 283 |
```

Image at the same place

```cpp
 279 |
 280 |       pointer
 281 |       operator->() const _GLIBCXX_NOEXCEPT
 282 |       { return static_cast<_Link_type> (_M_node)->_M_valptr(); }
 283 |
```

### function `0120ac16a0916196d959c0bebcabfb61` — core

`llvm::DenseMap<unsigned int, unsigned int, llvm::DenseMapInfo<unsigned int, void>, llvm::detail::DenseMapPair<unsigned int, unsigned int>>::~DenseMap()`

Source at `src/llvm/include/llvm/ADT/DenseMap.h:796:3`

```cpp
 794 |   }
 795 |
 796 |   ~DenseMap() {
 797 |     this->destroyAll();
 798 |     deallocate_buffer(Buckets, sizeof(BucketT) * NumBuckets, alignof(BucketT));
```

Image at the same place

```cpp
 794 |   }
 795 |
 796 |   ~DenseMap() {
 797 |     this->destroyAll();
 798 |     deallocate_buffer(Buckets, sizeof(BucketT) * NumBuckets, alignof(BucketT));
```

## Equal in core

| Component | Readers judged equal in core | Live rows there |
|---|---:|---:|
| `spelled_text` | 3 | 24 |
| `name_text` | 0 | 0 |
| `position` | 0 | 0 |
| Initialization order (unit only) | 0 | — |

`CharInfoTest.cpp` has 16 such rows, `DarwinSDKInfoTest.cpp` seven,
and `DiagnosticTest.cpp` one. The last is
`(anonymous namespace)::DiagnosticTest_diagnosticError_Test::TestBody()`
at `src/clang/unittests/Basic/DiagnosticTest.cpp:111:1`. One macro
argument at line 124 changes as follows.

```diff
-  EXPECT_EQ(ErrDiag->first, SourceLocation());
+  EXPECT_EQ(ErrDiag->first, ::llvm::SourceLocation());
```

A fourth reader, `SarifTest.cpp`, has one more `spelled_text` row.
Its unit verdict is unknown because two live rows are unknown.

## End of the run

**857 of 861 proposed, 103 of 104 readers accepted, conflicts 0, gaps 239.**
The four declared stays were `clang::TargetOptions`, `clang::isASCII(char)`,
`clang::isDigit` and `clang::isHexDigit`. The first plan exhausted the
two-judgment budget. Exit 1, no publication, no second plan. All 318 owned
input hashes matched before and after.

[All 239 first lines](items.tsv) are open proof gaps in
`SourceManagerTest.cpp` (229 Changed, 3 Removed, 3 Added,
3 DerivedIndeterminate and 1 DerivedChanged). Its digest hit the redundant
`operator~` pair. The first compiler difference in
`isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody` was
`adrp x25, :got:_ZTVN4llvm19TrivialModuleLoaderE` becoming
`adrp x24, :got:_ZTVN4llvm19TrivialModuleLoaderE`.

Two workers, 9 GiB scheduling budget, 1,757.18 s wall, 3,483.31 s CPU.
Peak shared pool use sampled once a minute was 13.25 GiB of 16
(current less inactive file pages), during the second verification.
Maximum process RSS was 1,556,092 KiB. No panic, memory stop or retry.

### Five slowest readers in the judged image

The logs give wall time for the entire verification job, including digest
work. They do not time the digest separately. The reader table includes
all job times and peak RSS. Queue and compiler times are excluded.

| Reader | Verify wall (s) | Peak RSS (MiB) |
|---|---:|---:|
| DiagnosticIDs.cpp | 30.602 | 1050.1 |
| Targets.cpp | 26.443 | 1469.5 |
| SourceManagerTest.cpp | 21.934 | 1165.2 |
| PPDirectives.cpp | 21.325 | 1142.0 |
| PPMacroExpansion.cpp | 20.252 | 1123.0 |

The comparison is limited to this stand-in and its supplied commands.
The store lists at most 50 live unequal rows per reader, with known
differences first. It gives neither an expression-level explanation of a
core difference nor a source location for a rejected map. No compiled
comparison was skipped and no reader was excluded.
