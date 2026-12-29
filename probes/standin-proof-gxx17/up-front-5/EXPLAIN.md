explained 3 of 3 keys; groups 25 over 61 rows; stable from run to run: yes

# Why these equal compiled readers have different digests

Stand-in reduced from real code. Clang Basic into full LLVM, level 22,
closed world, GNU++23, `-DNDEBUG`, g++ 13.3.0 and libstdc++ 13, aarch64.
Slip `67f253347a8c5e4feaeb904c6aeaa3dfc150dd56` (UNLANDED, unreviewed
digest), Kiln `b00f5e0dafa784e8a35620e4c373fff995343a5c`.
[Run and compiler comparison](RESULT.md) · [All sampled rows](cast-paths.tsv)
· [Two independent pin tests](#two-independent-pin-tests).

**Every sampled stream first differs in the first base-specifier index of a
cast.** The index increased by one in 33 rows and by two in 28. Both sides
had the same stream length, node kinds, cast kind, path length and innermost
file, line and column. The cast was `UncheckedDerivedToBase` in 40,
`DerivedToBase` in 12 and `BaseToDerived` in nine. The compiled comparison
was equal for all 12 readers. This accounts for 61 sampled rows out of
1,128 live differences. The rest were not inspected.

## Reading

The source locations include inherited member calls on `this`, a downcast
from a tree node and a destructor's member call. Each needs a path between
a derived class and a base. In these examples the first changed value is an
index into the current parse's base-specifier storage. Adding declarations
can shift that index even if the inheritance and the selected member remain
the same. The first difference gives no evidence here of a new lookup
candidate, using-directive or changed callee. It does not establish semantic
equality of every later field.

At this pin `kiln_ast/src/roles.rs:319` gives each path element the role
`Value("base-specifier index")`. In `kiln_sema/src/outcome/stream.rs:441`
that role reaches `raw` (line 412), which writes a WORD tag and a u32.
For each side I read the innermost expression's `cast_path` in that parse.
In all 61 pairs, tag 21 and the little-endian first index occurred at the
same position on each side, with the reported first difference inside
that word. The byte windows and paths came from a second extraction that
reproduced the original lengths, offsets and node chains.

## Three rows of HeaderSearch.cpp

The [ignored harness](https://github.com/christopherfretz/slip/commit/1e64275844d875318094deffcb8b9b9d7965ff5d)
reads the same declared input, plan and judged overlay
`98de7e46d45178a2ca4fb794e83c81ff105605cd64264e243a996551f125db13`.
It takes owned streams from the source with the judged move, then parses
the image with identity. The source keeps `clang::TargetOptions`,
`clang::isASCII(char)`, `clang::isDigit` and `clang::isHexDigit`.
Kiln's `first_difference` returns the zero-based offset and both chains.
Lengths and byte windows use the checked byte list in the stream's debug
representation. Places are one-based, resolved against each side's bytes.

- Source control, first key, separate parses with the same move — 479/479 bytes, equal.
- Image control, first key, separate parses with identity — 479/479 bytes, equal.

### `llvm::SmallString<32>::str() const`

`UncheckedDerivedToBase`, path `[10485, 10483, 2372, 2371]` → `[10487, 10485, 2372, 2371]`, byte 245 → 247.

```text
002eec8cba3be1cd4e10f1b69d342ba3 lengths 479/479, first byte 278 (zero-based).
before (inner first)
Expr(ImplicitCastExpr) src/llvm/include/llvm/ADT/SmallString.h:255:22
Expr(MemberExpr) src/llvm/include/llvm/ADT/SmallString.h:255:28
Expr(CXXMemberCallExpr) src/llvm/include/llvm/ADT/SmallString.h:255:22
Expr(CXXTemporaryObjectExpr) src/llvm/include/llvm/ADT/SmallString.h:255:12
Stmt(ReturnStmt) src/llvm/include/llvm/ADT/SmallString.h:255:5
Stmt(CompoundStmt) src/llvm/include/llvm/ADT/SmallString.h:254:39
Decl(CXXMethod) src/llvm/include/llvm/ADT/SmallString.h:254:27
253   /// Explicit conversion to StringRef.
254   [[nodiscard]] StringRef str() const {
255     return StringRef(this->data(), this->size());
256   }
257
after (inner first)
Expr(ImplicitCastExpr) src/llvm/include/llvm/ADT/SmallString.h:255:22
Expr(MemberExpr) src/llvm/include/llvm/ADT/SmallString.h:255:28
Expr(CXXMemberCallExpr) src/llvm/include/llvm/ADT/SmallString.h:255:22
Expr(CXXTemporaryObjectExpr) src/llvm/include/llvm/ADT/SmallString.h:255:12
Stmt(ReturnStmt) src/llvm/include/llvm/ADT/SmallString.h:255:5
Stmt(CompoundStmt) src/llvm/include/llvm/ADT/SmallString.h:254:39
Decl(CXXMethod) src/llvm/include/llvm/ADT/SmallString.h:254:27
253   /// Explicit conversion to StringRef.
254   [[nodiscard]] StringRef str() const {
255     return StringRef(this->data(), this->size());
256   }
257
```

### `std::_Rb_tree_iterator<…>::operator->() const`

`BaseToDerived`, path `[11356]` → `[11358]`, byte 92 → 94.

```text
00a9ec23d0641ae3750bf6af1baebe37 lengths 316/316, first byte 219 (zero-based).
before (inner first)
Expr(CXXStaticCastExpr) /usr/include/c++/13/bits/stl_tree.h:282:16
Expr(MemberExpr) /usr/include/c++/13/bits/stl_tree.h:282:51
Expr(CXXMemberCallExpr) /usr/include/c++/13/bits/stl_tree.h:282:16
Stmt(ReturnStmt) /usr/include/c++/13/bits/stl_tree.h:282:9
Stmt(CompoundStmt) /usr/include/c++/13/bits/stl_tree.h:282:7
Decl(CXXMethod) /usr/include/c++/13/bits/stl_tree.h:281:7
280       pointer
281       operator->() const _GLIBCXX_NOEXCEPT
282       { return static_cast<_Link_type> (_M_node)->_M_valptr(); }
283
284       _Self&
after (inner first)
Expr(CXXStaticCastExpr) /usr/include/c++/13/bits/stl_tree.h:282:16
Expr(MemberExpr) /usr/include/c++/13/bits/stl_tree.h:282:51
Expr(CXXMemberCallExpr) /usr/include/c++/13/bits/stl_tree.h:282:16
Stmt(ReturnStmt) /usr/include/c++/13/bits/stl_tree.h:282:9
Stmt(CompoundStmt) /usr/include/c++/13/bits/stl_tree.h:282:7
Decl(CXXMethod) /usr/include/c++/13/bits/stl_tree.h:281:7
280       pointer
281       operator->() const _GLIBCXX_NOEXCEPT
282       { return static_cast<_Link_type> (_M_node)->_M_valptr(); }
283
284       _Self&
```

### `llvm::DenseMap<unsigned, unsigned>::~DenseMap()`

`UncheckedDerivedToBase`, path `[7715]` → `[7716]`, byte 35 → 36.

```text
0120ac16a0916196d959c0bebcabfb61 lengths 711/711, first byte 218 (zero-based).
before (inner first)
Expr(ImplicitCastExpr) src/llvm/include/llvm/ADT/DenseMap.h:797:5
Expr(MemberExpr) src/llvm/include/llvm/ADT/DenseMap.h:797:11
Expr(CXXMemberCallExpr) src/llvm/include/llvm/ADT/DenseMap.h:797:5
Stmt(ExprStmt) src/llvm/include/llvm/ADT/DenseMap.h:797:5
Stmt(CompoundStmt) src/llvm/include/llvm/ADT/DenseMap.h:796:15
Decl(CXXDestructor) src/llvm/include/llvm/ADT/DenseMap.h:796:3
795
796   ~DenseMap() {
797     this->destroyAll();
798     deallocate_buffer(Buckets, sizeof(BucketT) * NumBuckets, alignof(BucketT));
799   }
after (inner first)
Expr(ImplicitCastExpr) src/llvm/include/llvm/ADT/DenseMap.h:797:5
Expr(MemberExpr) src/llvm/include/llvm/ADT/DenseMap.h:797:11
Expr(CXXMemberCallExpr) src/llvm/include/llvm/ADT/DenseMap.h:797:5
Stmt(ExprStmt) src/llvm/include/llvm/ADT/DenseMap.h:797:5
Stmt(CompoundStmt) src/llvm/include/llvm/ADT/DenseMap.h:796:15
Decl(CXXDestructor) src/llvm/include/llvm/ADT/DenseMap.h:796:3
795
796   ~DenseMap() {
797     this->destroyAll();
798     deallocate_buffer(Buckets, sizeof(BucketT) * NumBuckets, alignof(BucketT));
799   }
```

## Grouped first differences

The first 50 listed rows of HeaderSearch.cpp and the first listed row
of each of the other 11 readers. Reader counts are distinct within each
group. The parent is the next node out from the cast.

| Innermost | Parent | Innermost file | Rows | Readers | Example key |
|---|---|---|---:|---:|---|
| ImplicitCastExpr | CallExpr | `/usr/include/c++/13/tuple` | 7 | 5 | `026e55a58aaae740e807b4ada985532b` |
| ImplicitCastExpr | MemberExpr | `src/llvm/include/llvm/ADT/SmallVector.h` | 6 | 4 | `0ae436c3af084497fa960148ffbdaed2` |
| ImplicitCastExpr | MemberExpr | `/usr/include/c++/13/bits/stl_vector.h` | 5 | 1 | `03b6ed305d760ce27f2e3b22d2daff20` |
| ImplicitCastExpr | MemberExpr | `src/llvm/include/llvm/ADT/DenseMap.h` | 5 | 2 | `0120ac16a0916196d959c0bebcabfb61` |
| ImplicitCastExpr | MemberExpr | `src/llvm/include/llvm/ADT/StringMap.h` | 5 | 2 | `02af8621da0ef5e6697d792796d52971` |
| CXXStaticCastExpr | MemberExpr | `src/llvm/include/llvm/ADT/DenseMap.h` | 4 | 1 | `0a1487693c7aedafda7a59d52f4bf7f8` |
| ImplicitCastExpr | MemberExpr | `src/llvm/include/llvm/ADT/PointerUnion.h` | 3 | 1 | `07671485d3ecb0266c2827179788de3d` |
| ImplicitCastExpr | MemberExpr | `src/llvm/include/llvm/ADT/SmallString.h` | 3 | 1 | `002eec8cba3be1cd4e10f1b69d342ba3` |
| CXXStaticCastExpr | ImplicitCastExpr | `src/llvm/include/llvm/ADT/DenseMap.h` | 2 | 1 | `08e705b994ef870d121462379aaef591` |
| CXXStaticCastExpr | MemberExpr | `src/llvm/include/llvm/ADT/iterator.h` | 2 | 1 | `02eac4464b10fea8ac852127d57ba283` |
| ImplicitCastExpr | CXXConstructExpr | `/usr/include/c++/13/bits/stl_function.h` | 2 | 1 | `09ea521278ea7447dd3d00272a5c0927` |
| ImplicitCastExpr | CXXConstructExpr | `/usr/include/c++/13/bits/stl_iterator.h` | 2 | 1 | `0bbfc44902266e839c97a4b0ee5dd920` |
| ImplicitCastExpr | CXXConstructExpr | `src/llvm/include/llvm/ADT/StringMap.h` | 2 | 1 | `083d5dc41471a09b61482cc0e4d595b2` |
| ImplicitCastExpr | MemberExpr | `/usr/include/c++/13/bits/vector.tcc` | 2 | 1 | `1157945946fef8883d9b10ac975ba9a2` |
| CXXStaticCastExpr | MemberExpr | `/usr/include/c++/13/bits/stl_tree.h` | 1 | 1 | `00a9ec23d0641ae3750bf6af1baebe37` |
| ImplicitCastExpr | CXXConstructExpr | `/usr/include/c++/13/bits/stl_vector.h` | 1 | 1 | `145310b9d18340a5589952d3060998d6` |
| ImplicitCastExpr | CXXOperatorCallExpr | `/usr/include/c++/13/bits/stl_algo.h` | 1 | 1 | `1c1c689bc305d28ec0ffac22a13c285b` |
| ImplicitCastExpr | CallExpr | `/usr/include/c++/13/bits/stl_vector.h` | 1 | 1 | `05c4ea3ab09c1e634d32d4c9b4ce82fb` |
| ImplicitCastExpr | MemberExpr | `/usr/include/c++/13/bits/stl_bvector.h` | 1 | 1 | `1ea22a605fdaa708f4969e1832f1a700` |
| ImplicitCastExpr | MemberExpr | `/usr/include/c++/13/bits/stl_tree.h` | 1 | 1 | `00caa603606f7afbf788b91e086a0ed9` |
| ImplicitCastExpr | MemberExpr | `/usr/include/c++/13/bits/unique_ptr.h` | 1 | 1 | `0c625de3dbccc034ff925e55b659ba0f` |
| ImplicitCastExpr | MemberExpr | `/usr/include/c++/13/optional` | 1 | 1 | `0213f1da71b3fed59cf842ae0a518717` |
| ImplicitCastExpr | MemberExpr | `src/clang/include/clang/Lex/Preprocessor.h` | 1 | 1 | `13c231d3e5071c0f12e25185a828a925` |
| ImplicitCastExpr | MemberExpr | `src/clang/lib/Lex/HeaderSearch.cpp` | 1 | 1 | `0ad19408dbea7adeb251ed944d45ed13` |
| ImplicitCastExpr | ReturnStmt | `/usr/include/c++/13/bits/stl_vector.h` | 1 | 1 | `0f8d8ec73621493e7a64f4f2384cecc1` |

## Two independent pin tests

The front-end change suffices to turn both selected tests on base Slip
`0178d8920273804f1aaf4bd767eb4a4c7a648d28`. Its gitlink is
`25477ed88fb0d2f3365ee3794569bfdcaa1b95f8` (old). Both passed there.
Both failed with `b00f5e0dafa784e8a35620e4c373fff995343a5c` (new),
just as on the measured Slip branch. The disposable base build needed
two mechanical enum adaptations to compile with the new API. It ignored
the extra collision field in the namespace error formatter and trapped
on `DestinationInlineMismatch`. The trap never ran. Only one test per
family was isolated.

Each program uses its original two translation units, C++17, the source
directory as an include root, read-only `dep/`, an empty policy and no
explicit stays. Each ran separately with the engine, closed world, placement
assumptions, judged control, back-out enabled and a 20-round limit.
I compared the stored overlays and verification shards, then logged the
selection, candidates and guard results in disposable builds. The traced
runs reproduced all four ends.

**The changed branch in both programs** is the selection of a partial
move. Neither passes a namespace declaration. In `world::select`,
`DeclIdentityMove::new` gets `legacy` → `acme`, the entity IDs below and
an empty retained-specializations slice. Unselected ordinary declarations
stay implicitly. The old destination check sees a using-declaration
against a function or function template and returns `DestinationCollision`.
The new `movement.rs::check_candidate` accepts the same entity already
visible through a using-directive (`arrival.entities.contains(&entity)`).
There is no selected-namespace merge in these two calls.

On error `World::identity_move` converts the result to `None` with
`.ok()`. In judged partial placement, `claims.rs` chooses
`Movement::Unplanned`, so `spell::dependent_binding` tries
`unplanned_key`. On success it chooses `Movement::Selected` and uses
`definition_set_key_after_move`. That supplies the extra observer's
role 255 (`DEFINITION_CANDIDATES`) with `candidate_only=true`.
For each compared trial the post-image file hashes and expected spelling
were identical across pins. The blocks below give the complete spelling,
all role rows for that spelling and that reader's full spelling verdict.
The candidate blocks give the lookup mode, target and found declarations
and both complete identity byte strings in hex. IDs are parse-local.

### Directive in c.cpp

`kept_callee.rs:104`, clang++ 19. Old `refusal_free`, three changed
files. New `base_verified`, zero. At verify round 9223372036854775811,
spelling 0, `a.h:4:48`, `acme::isa`, the source has a qualified lookup
of `third::isa` through a directive. The target remains `third::isa` in
the image, but the found declaration is now the `acme::isa` using-shadow.
The old reader had no role here. The new one reports a different set.

The first selection moves the using-declaration, Token, the template
parameter T and go. The colliding `legacy::Opt` stays. A subsequent
selection in c.cpp moves only the using-declaration and Token, leaving
go and T too. Both calls have the same collision on the old pin and both
succeed on the new one. For the first trial the old fallback computes
the same key under whole rename and identity, then
`moved_name_can_answer=true` vetoes it. The new partial key is available.
A later fallback in the new run is outside this compared trial.

#### Program

`dep/d.h`

```cpp
#pragma once
namespace third { template <class To, class From> bool isa(const From &f) { return f.kind == To::K; }
inline int f(int a) { return a + 1; }
 }
namespace acme { using namespace third; }
namespace acme { struct Opt { int d; };
 }
```

`t.h`

```cpp
#pragma once
#include "dep/d.h"
namespace legacy {
using acme::isa;
struct Token { int kind; static constexpr int K = 3; };
}
```

`a.h`

```cpp
#pragma once
#include "t.h"
namespace legacy {
template <class T> int go(const T &v) { return acme::isa<Token>(v) + 1; }
}
```

`m.cpp`

```cpp
#include "a.h"
int two();
int main() { legacy::Token t{3}; return legacy::go(t) + two(); }
```

`c.cpp`

```cpp
#include "a.h"
namespace legacy { struct Opt { int x; }; }
int two() { legacy::Opt o{5}; return o.x; }
```

#### Full rows

**Old pin**

```text
SELECT ["legacy"] -> ["acme"]
moved ["DeclId(84) Using legacy::isa", "DeclId(86) CXXRecord legacy::Token", "DeclId(90) TemplateTypeParm legacy::T", "DeclId(93) FunctionTemplate legacy::go"]
retained []
result DestinationCollision { incoming: DeclId(84), existing: DeclId(75) } DeclId(84) Using legacy::isa vs DeclId(75) FunctionTemplate third::isa
UNPLANNED c.cpp WrittenRefId(14) key=Some(Digest(7fe1138f124d5106140e3b095bc9bb49e7a9d4d928f7599043186a563b9f9ac7)) moved_name_can_answer=Some(true)
ROW WrittenRefId(14) Span { lo: Loc(20981), hi: Loc(20984) } whole
Qualified third::isa DeclId(75) third::isa DeclId(75)
  decl_key  492902000000004e01000000050000007468697264000300000069736101020000002e00002e000000000000000000000002010000000003010e00000000010000000000
  found_key 492902000000004e01000000050000007468697264000300000069736101020000002e00002e000000000000000000000002010000000003010e00000000010000000000
ROW WrittenRefId(14) Span { lo: Loc(20981), hi: Loc(20984) } identity
Qualified third::isa DeclId(75) third::isa DeclId(75)
  decl_key  492902000000004e01000000050000007468697264000300000069736101020000002e00002e000000000000000000000002010000000003010e00000000010000000000
  found_key 492902000000004e01000000050000007468697264000300000069736101020000002e00002e000000000000000000000002010000000003010e00000000010000000000
```

```json
{
  "overlay": "915e0a7f6bc4a76932bbe61e16b13902e274ef51d4f01f1c6490a2b55192e14f",
  "observer": "9a5c4b291ecd9c5a34f37efcfa7eb3c4d2b8fc4bd791429a2c0a6c17201da62e",
  "spelling": {
    "file": 0,
    "lo": 92,
    "hi": 101,
    "key": "7fe1138f124d5106140e3b095bc9bb49e7a9d4d928f7599043186a563b9f9ac7"
  },
  "spelling_roles": [
    {
      "spelling": 0,
      "observer": "4c4f07180dadc825ad999ec748f74f9968f09dc524c6950cfedf7ec5077be889",
      "role": 255,
      "pre_lo": 94,
      "pre_hi": 103,
      "candidate_only": true
    }
  ],
  "spellings": {
    "seen": 3,
    "held": [
      {
        "first": 1,
        "count": 2
      }
    ],
    "failed": [
      {
        "index": 0,
        "found": null,
        "name": "<unresolved name: dependent>"
      }
    ]
  }
}
```

**New pin**

```text
SELECT ["legacy"] -> ["acme"]
moved ["DeclId(84) Using legacy::isa", "DeclId(86) CXXRecord legacy::Token", "DeclId(90) TemplateTypeParm legacy::T", "DeclId(93) FunctionTemplate legacy::go"]
retained []
result Ok
SELECTED c.cpp WrittenRefId(14) key=Some(Digest(7fe1138f124d5106140e3b095bc9bb49e7a9d4d928f7599043186a563b9f9ac7))
ROW WrittenRefId(14) Span { lo: Loc(20981), hi: Loc(20984) } partial
Qualified third::isa DeclId(75) third::isa DeclId(75)
  decl_key  492902000000004e01000000050000007468697264000300000069736101020000002e00002e000000000000000000000002010000000003010e00000000010000000000
  found_key 492902000000004e01000000050000007468697264000300000069736101020000002e00002e000000000000000000000002010000000003010e00000000010000000000
```

```json
{
  "overlay": "a5b264d8202adb432bdb7fe4f2914e7784be968e3477e46d40749d6d1947e379",
  "observer": "9a5c4b291ecd9c5a34f37efcfa7eb3c4d2b8fc4bd791429a2c0a6c17201da62e",
  "spelling": {
    "file": 0,
    "lo": 92,
    "hi": 101,
    "key": "7fe1138f124d5106140e3b095bc9bb49e7a9d4d928f7599043186a563b9f9ac7"
  },
  "spelling_roles": [
    {
      "spelling": 0,
      "observer": "4c4f07180dadc825ad999ec748f74f9968f09dc524c6950cfedf7ec5077be889",
      "role": 255,
      "pre_lo": 94,
      "pre_hi": 103,
      "candidate_only": true
    },
    {
      "spelling": 0,
      "observer": "9a5c4b291ecd9c5a34f37efcfa7eb3c4d2b8fc4bd791429a2c0a6c17201da62e",
      "role": 255,
      "pre_lo": 94,
      "pre_hi": 103,
      "candidate_only": true
    }
  ],
  "spellings": {
    "seen": 3,
    "held": [
      {
        "first": 1,
        "count": 2
      }
    ],
    "failed": [
      {
        "index": 0,
        "found": "3c13117ef4227117738535db1b9867099b6a1039f1d03fd85c0cb1e6c0be82b2",
        "name": "<different definition-time candidate set>"
      }
    ]
  }
}
```

Image lookup with the new observer role

```text
ROW WrittenRefId(14) Span { lo: Loc(20977), hi: Loc(20980) } identity
Qualified third::isa DeclId(75) acme::isa DeclId(85)
  decl_key  492902000000004e01000000050000007468697264000300000069736101020000002e00002e000000000000000000000002010000000003010e00000000010000000000
  found_key 490a00000000004e010000000400000061636d650003000000697361084e010000000400000061636d65014e010000000400000061636d6500000000492902000000004e01000000050000007468697264000300000069736101020000002e00002e000000000000000000000002010000000003010e0000000001000000000000
```

### Candidate under the old root in two.cpp

`unplanned_reader.rs:627`, g++ 14. Old `base_verified`, zero changed
files. New `refusal_free`, four. At verify round 9223372036854775809,
spelling 5, `opt.h:7:18`, `detail::twist`, the declaration and lookup
origin both map from `legacy::detail::twist` to `acme::detail::twist`.
The new observer checks the expected key successfully. The using-declaration
that prevented the old selection names a different function, `third::look`.

The selection includes both template parameters, twist, Opt, S and
the using-declaration for look. The colliding `legacy::only(char)` stays.
Whole rename and identity give different keys for twist, so the old
`unmoved_definition_set_key` returns `None` before the guard can run.
The partial key on the new pin equals the image key.

#### Program

`dep/dep.h`

```cpp
#pragma once
namespace acme { struct Dep { int n; }; }
namespace acme { inline int only(char) { return 2; } }
namespace third { inline int look(int v) { return v; } }
namespace acme { using namespace third; }
```

`opt.h`

```cpp
#pragma once

namespace legacy { namespace detail { template <class T> T twist(T &t) { return t; } } }
namespace legacy {
template <class T> struct Opt {
  T v;
  Opt(T &&y) : v(detail::twist(y)) {}
  int get() const { return v.n; }
};
}
namespace legacy { struct S { int n; }; }
```

`c.h`

```cpp
#pragma once
#include "dep/dep.h"
#include "opt.h"
namespace legacy { using third::look; }
namespace legacy { inline int only(char) { return 1; } }
```

`m.cpp`

```cpp
#include "opt.h"
int two();
int main() { legacy::S s{3}; legacy::Opt<legacy::S> o(static_cast<legacy::S &&>(s)); return o.get() + two(); }
```

`two.cpp`

```cpp
#include "c.h"
int two() { return legacy::look(3) + legacy::only('a'); }
```

#### Full rows

**Old pin**

```text
SELECT ["legacy"] -> ["acme"]
moved ["DeclId(88) TemplateTypeParm legacy::detail::T", "DeclId(91) FunctionTemplate legacy::detail::twist", "DeclId(93) TemplateTypeParm legacy::T", "DeclId(95) ClassTemplate legacy::Opt", "DeclId(101) CXXRecord legacy::S", "DeclId(104) Using legacy::look"]
retained []
result DestinationCollision { incoming: DeclId(104), existing: DeclId(83) } DeclId(104) Using legacy::look vs DeclId(83) Function third::look(int)
UNPLANNED two.cpp WrittenRefId(10) key=None moved_name_can_answer=None
ROW WrittenRefId(10) Span { lo: Loc(22414), hi: Loc(22419) } whole
Qualified legacy::detail::twist DeclId(91) legacy::detail::twist DeclId(91)
  decl_key  492902000000004e020000000400000061636d650600000064657461696c0005000000747769737401010000002e000000000000000000000e000000000000000000010000000003000e00000000000000000000
  found_key 492902000000004e020000000400000061636d650600000064657461696c0005000000747769737401010000002e000000000000000000000e000000000000000000010000000003000e00000000000000000000
ROW WrittenRefId(10) Span { lo: Loc(22414), hi: Loc(22419) } identity
Qualified legacy::detail::twist DeclId(91) legacy::detail::twist DeclId(91)
  decl_key  492902000000004e02000000060000006c65676163790600000064657461696c0005000000747769737401010000002e000000000000000000000e000000000000000000010000000003000e00000000000000000000
  found_key 492902000000004e02000000060000006c65676163790600000064657461696c0005000000747769737401010000002e000000000000000000000e000000000000000000010000000003000e00000000000000000000
```

```json
{
  "overlay": "42fc038a6e80d5051689bc736df74cd4c1bc81ea00ce1142ba6dabb2c14f6a78",
  "observer": "8786fba9508abb8ab74fe9fce22319d9adc2e40197e3211b844a42fd4f41873c",
  "spelling": {
    "file": 2,
    "lo": 174,
    "hi": 187,
    "key": "8152a9ea85137dede2f241178c9c69f4589f232db85bf4aa42ffc91eb694f7d5"
  },
  "spelling_roles": [
    {
      "spelling": 5,
      "observer": "687d9cfc7a4a4ffd0fff4244ba45afb3c76bc49db9d8097033c77a83e3999be1",
      "role": 255,
      "pre_lo": 178,
      "pre_hi": 191,
      "candidate_only": true
    }
  ],
  "spellings": {
    "seen": 3,
    "held": [
      {
        "first": 6,
        "count": 2
      }
    ],
    "failed": [
      {
        "index": 5,
        "found": null,
        "name": "<unresolved name: dependent>"
      }
    ]
  }
}
```

**New pin**

```text
SELECT ["legacy"] -> ["acme"]
moved ["DeclId(88) TemplateTypeParm legacy::detail::T", "DeclId(91) FunctionTemplate legacy::detail::twist", "DeclId(93) TemplateTypeParm legacy::T", "DeclId(95) ClassTemplate legacy::Opt", "DeclId(101) CXXRecord legacy::S", "DeclId(104) Using legacy::look"]
retained []
result Ok
SELECTED two.cpp WrittenRefId(10) key=Some(Digest(8152a9ea85137dede2f241178c9c69f4589f232db85bf4aa42ffc91eb694f7d5))
ROW WrittenRefId(10) Span { lo: Loc(22414), hi: Loc(22419) } partial
Qualified legacy::detail::twist DeclId(91) legacy::detail::twist DeclId(91)
  decl_key  492902000000004e020000000400000061636d650600000064657461696c0005000000747769737401010000002e000000000000000000000e000000000000000000010000000003000e00000000000000000000
  found_key 492902000000004e020000000400000061636d650600000064657461696c0005000000747769737401010000002e000000000000000000000e000000000000000000010000000003000e00000000000000000000
```

```json
{
  "overlay": "377c4f549ef6b5da3c9575b06db32369e87660f3fb886ac1ec7c6aa1a66e0730",
  "observer": "8786fba9508abb8ab74fe9fce22319d9adc2e40197e3211b844a42fd4f41873c",
  "spelling": {
    "file": 2,
    "lo": 174,
    "hi": 187,
    "key": "8152a9ea85137dede2f241178c9c69f4589f232db85bf4aa42ffc91eb694f7d5"
  },
  "spelling_roles": [
    {
      "spelling": 5,
      "observer": "687d9cfc7a4a4ffd0fff4244ba45afb3c76bc49db9d8097033c77a83e3999be1",
      "role": 255,
      "pre_lo": 178,
      "pre_hi": 191,
      "candidate_only": true
    },
    {
      "spelling": 5,
      "observer": "8786fba9508abb8ab74fe9fce22319d9adc2e40197e3211b844a42fd4f41873c",
      "role": 255,
      "pre_lo": 178,
      "pre_hi": 191,
      "candidate_only": true
    }
  ],
  "spellings": {
    "seen": 3,
    "held": [
      {
        "first": 5,
        "count": 3
      }
    ],
    "failed": []
  }
}
```

Image lookup with the new observer role

```text
ROW WrittenRefId(10) Span { lo: Loc(22398), hi: Loc(22403) } identity
Qualified acme::detail::twist DeclId(91) acme::detail::twist DeclId(91)
  decl_key  492902000000004e020000000400000061636d650600000064657461696c0005000000747769737401010000002e000000000000000000000e000000000000000000010000000003000e00000000000000000000
  found_key 492902000000004e020000000400000061636d650600000064657461696c0005000000747769737401010000002e000000000000000000000e000000000000000000010000000003000e00000000000000000000
```

Only included headers are shown. The common unused lookup fixture and the unused standard-library stub do not enter either translation unit.
