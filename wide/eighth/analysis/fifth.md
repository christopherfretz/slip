## 1. Images by first error

| First error | Fourth pass | This pass |
|---|---|---|
| `expected namespace name` | 522 | 0 |
| `use of undeclared identifier 'clang'` | 93 | 0 |
| `no member named 'clang' in the global namespace` | 222 | 0 |
| `expected identifier` | 134 | 0 |
| `nested name specifier in a declaration` | 3 | 0 |
| any other | - | 0 |
| images not parsed | 1,054 | 0 |

## 2. Using-directives of owned files that name `clang`

owned files 2407, files in the image's overlay 2200

| The directive names | Retargeted | Kept |
|---|---|---|
| `clang` itself | 927 | 3 |
| a namespace in `clang` | 345 | 0 |

files where the image writes one that the source has not: none

files that keep `using namespace clang;`: 3, of them with no edit at all 3
- `src/clang/lib/DirectoryWatcher/default/DirectoryWatcher-not-implemented.cpp`: 1 (the file has no edit)
- `src/clang/lib/DirectoryWatcher/mac/DirectoryWatcher-mac.cpp`: 1 (the file has no edit)
- `src/clang/lib/DirectoryWatcher/windows/DirectoryWatcher-windows.cpp`: 1 (the file has no edit)

## 3. `place_read_two_ways`

0 items, by file:

## 4. Readers by records and digest

- `digest_table`: `{"accepted": {"equal": 24, "equal_in_core": 0, "different": 0, "unknown": 0}, "undecided": {"equal": 882, "equal_in_core": 0, "different": 0, "unknown": 0}, "refused": {"equal": 329, "equal_in_core": 7, "different": 0, "unknown": 0}}`
- `digest_rows_not_live_unequal`: `{"readers": 1099, "different": 0, "added": 41617, "removed": 0}`
- `map_refusals`: `[]`
- `digest_unknown_reasons`: `[]`
- `accepted_by_records_digest_different`: `{"readers": 0, "first": null}`

## 5. The movement states of the readers, first round

plan `db86bb4f4c4d`: 1242 shards, 1242 with a state

| State | Readers |
|---|---|
| `whole_renamed` | 1046 |
| `has_movement` | 182 |
| `nothing_moves` | 14 |

## 6. The three places of a kept qualified name

### `SemaConcept.h:277`

images that fail first here: 0
the source: `return clang::subsumes(PDNF, QCNF, E);`
the image: `bool subsumes(const NormalForm &PDNF, const NormalForm &QCNF,`; `Subsumes = subsumes(PDNF, QCNF, E);`; `return ::llvm::subsumes(PDNF, QCNF, E);`

```json
{
 "path": "src/clang/include/clang/Sema/SemaConcept.h",
 "lo": 10371,
 "hi": 10386,
 "slot": null,
 "classes": [
  "spell_rejected"
 ],
 "candidates": 1,
 "rung": 1,
 "comparison": "reader",
 "base_readers": [],
 "refutations": []
}
```

### `RecursiveASTVisitor.h:631`

images that fail first here: 0
the source: `if (::clang::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \`
the image: `if (::llvm::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \`; `if (::llvm::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \`

```json
{
 "path": "src/clang/include/clang/AST/RecursiveASTVisitor.h",
 "lo": 28412,
 "hi": 28441,
 "slot": null,
 "classes": [
  "proposed"
 ],
 "candidates": 1,
 "rung": 1,
 "comparison": "reader",
 "base_readers": [],
 "refutations": []
}
```

```json
{
 "path": "src/clang/include/clang/AST/RecursiveASTVisitor.h",
 "lo": 28443,
 "hi": 28462,
 "slot": null,
 "classes": [
  "unedited"
 ],
 "candidates": 0,
 "rung": 0,
 "comparison": "reader",
 "base_readers": [],
 "refutations": []
}
```

### `ASTMatchersMacros.h:234`

images that fail first here: 0
the source: `: public ::clang::ast_matchers::internal::MatcherInterface<NodeType> {   \`
the image: `: public ::llvm::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<NodeType> {   \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<NodeType> {   \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<NodeType> {   \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<No

```json
{
 "path": "src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h",
 "lo": 13817,
 "hi": 13866,
 "slot": null,
 "classes": [
  "spell_rejected"
 ],
 "candidates": 1,
 "rung": 1,
 "comparison": "reader",
 "base_readers": [],
 "refutations": []
}
```

