868 readers not accepted: 827 `not_parsed`, 41 `mismatch`.

| First error of a reader that does not parse | Readers |
|---|---:|
| use of undeclared identifier 'StringLiteralClass' | 827 |

In full, the most frequent: `include/clang/AST/Expr.h:1963:33: use of undeclared identifier 'StringLiteralClass'` (827 readers).

Readers that parse: 180955 findings in all; at most 64 are listed for a reader.

| Kind, listed findings | Findings | Hashes before and after equal | different |
|---|---:|---:|---:|
| `derived_indeterminate` | 2615 | 2615 | 0 |
| `changed` | 3 | 0 | 3 |
| `removed` | 3 | 0 | 3 |
| `added` | 3 | 0 | 3 |

One `derived_indeterminate`, of the reader `lib/AST/DeclObjC.cpp`:

```json
{
 "kind": "derived_indeterminate",
 "key": "804e87d2b83a863d009cd04820fc42be7e271982f9ddd3e4c553927898011a20",
 "file": "include/clang/AST/CanonicalType.h",
 "pre": "c2bb651bb4174befb161df7fc59c5ecc01fc778658a8609efe0d8d56dd9951f4",
 "post": "c2bb651bb4174befb161df7fc59c5ecc01fc778658a8609efe0d8d56dd9951f4",
 "name": "bindings in the base-clause of clang::CanTypeIterator<const clang::QualType *>",
 "where": {
  "pre": {
   "file": "include/clang/AST/CanonicalType.h",
   "line": 402,
   "column": 8,
   "node": "substitution",
   "what": "unaccounted substitution/unaccounted"
  },
  "post": {
   "file": "include/clang/AST/CanonicalType.h",
   "line": 402,
   "column": 8,
   "node": "substitution",
   "what": "unaccounted substitution/unaccounted"
  }
 }
}
```

One `changed`, of the reader `lib/AST/DeclObjC.cpp`:

```json
{
 "kind": "changed",
 "key": "5a5cacab5fd2e737f0d695fdae7659124ddb127d00bcfc42ea5d7bf2e918bd5b",
 "file": "include/clang/AST/Stmt.h",
 "pre": "8023b3e8357b3a2a153ae214b1ebe8c49b5b2bbba1ae6222e78853a346cc3692",
 "post": "e72a8c1d7218936d5906d92ca9404094504c8e77a730895e89d56689393c70ba",
 "name": "clang::Stmt::StmtClass",
 "where": {
  "pre": {
   "file": "include/clang/AST/Stmt.h",
   "line": 86,
   "column": 8,
   "node": "enumeration",
   "what": "refers to clang::Stmt::StringLiteralClass"
  },
  "post": {
   "file": "include/clang/AST/Stmt.h",
   "line": 86,
   "column": 8,
   "node": "enumeration",
   "what": "refers to clang::Stmt::StringLiteral_clangClass"
  }
 }
}
```

One `removed`, of the reader `lib/AST/DeclObjC.cpp`:

```json
{
 "kind": "removed",
 "key": "9b899ff5a5eda816bc271d261e2b226307ac8a53c9d40272fd21a3e6d4f887f4",
 "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
 "pre": "f135b78c9249fec93aa2d77bd8f7bb4fdd6149a9ac3ef6687c57ef25cebc20e7",
 "post": null,
 "name": "clang::Stmt::StringLiteralClass",
 "where": {
  "pre": {
   "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
   "line": 86,
   "column": 1,
   "node": "enumerator",
   "what": ""
  },
  "post": {
   "file": "",
   "line": 0,
   "column": 0,
   "node": "",
   "what": ""
  }
 }
}
```

One `added`, of the reader `lib/AST/DeclObjC.cpp`:

```json
{
 "kind": "added",
 "key": "9c395f292994d74a7f173d2b4abb0dab416b282ea7d83a87710c7e87c348728a",
 "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
 "pre": null,
 "post": "f135b78c9249fec93aa2d77bd8f7bb4fdd6149a9ac3ef6687c57ef25cebc20e7",
 "name": "clang::Stmt::StringLiteral_clangClass",
 "where": {
  "pre": {
   "file": "",
   "line": 0,
   "column": 0,
   "node": "",
   "what": ""
  },
  "post": {
   "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
   "line": 86,
   "column": 1,
   "node": "enumerator",
   "what": ""
  }
 }
}
```
