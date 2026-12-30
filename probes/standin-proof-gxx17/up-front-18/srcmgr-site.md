# SourceManager.cpp, line 47 — UNREVIEWED Run F

The refuted text was `SrcMgr` in `using namespace SrcMgr;`. Neither
candidate was written there. The [query](asked.tsv) returned
`llvm::SrcMgr` and `::llvm::SrcMgr`, in that order. Both had `Binds`
and `as_written = false`. Judgment 2 used the second spelling.

## Source and stored images

All excerpts are physical lines 42–50 of `src/clang/lib/Basic/SourceManager.cpp`.
The two directives are lines 46 and 47. The excerpts come from the
original file and the post-image blobs of the two Run F overlays.

### Source

```cpp
#include <tuple>
#include <utility>
#include <vector>

using namespace clang;
using namespace SrcMgr;
using llvm::MemoryBuffer;

#define DEBUG_TYPE "source-manager"
```

### Judgment 1

```cpp
#include <tuple>
#include <utility>
#include <vector>

using namespace clang;
using namespace SrcMgr;
using llvm::MemoryBuffer;

#define DEBUG_TYPE "source-manager"
```

### Judgment 2

```cpp
#include <tuple>
#include <utility>
#include <vector>

using namespace ::llvm;
using namespace ::llvm::SrcMgr;
using llvm::MemoryBuffer;

#define DEBUG_TYPE "source-manager"
```

## Judgment 1 diagnostics

```text
SourceManager.cpp:46:17: expected namespace name
SourceManager.cpp:47:17: expected namespace name
```

The first caret points at `clang` (byte range [1517, 1522)), the second
at `SrcMgr` ([1540, 1546)). Offsets start at zero. The two diagnostic
refutations in the first judgment record both targets as `unedited`.
The reader shard reports two errors and retains the first message.
The second message and both caret offsets are in the judgment's
`site_ladders.blame[0].refutations`. The spelling answer at index 23179
records `<unresolved name: resolution failed>`, role `UsingDirective`
and calibration `Skipped/Unresolved`. Judgment 2 reports zero errors.

## Scope and include order

Line 47 is at global scope in both images. No namespace definition
encloses it. A using-directive affects lookup without opening a namespace.

- In the source, line 46 makes the members of `::clang` available to
  unqualified lookup. Line 47 names the nested namespace `::clang::SrcMgr`.
- In judgment 1 the header has already moved that namespace to
  `::llvm::SrcMgr`. Line 46 still names the old root `clang`, which fails
  lookup. No preceding directive brings the members of `::llvm` into
  scope here. Line 47 still names bare `SrcMgr`. Line 48 names only
  `llvm::MemoryBuffer` and comes later.
- In judgment 2 line 46 names `::llvm` and line 47 explicitly names
  `::llvm::SrcMgr`.

**The destination is declared before the site.** Line 13 directly includes
`clang/Basic/SourceManager.h`. In the source that header opens
`namespace clang {` at line 62. In both overlays it opens
`namespace llvm {` instead, then `namespace SrcMgr {` at line 72.
The braces close at lines 541 and 2039, before control returns to the
including file. The closing comment at 2039 still says `clang`.

The existing LLVM namespace is also visible before that header reaches
line 62. The following include chain is present in both reader images.
Each line except the last gives the include of the next file.

```text
src/clang/lib/Basic/SourceManager.cpp:13
  clang/Basic/SourceManager.h:37
    clang/Basic/Diagnostic.h:17
      clang/Basic/DiagnosticIDs.h:17
        clang/Basic/LLVM.h:21
          llvm/Support/Casting.h:18
            llvm/Support/type_traits.h:20  namespace llvm {
```

`llvm/Support/Casting.h:24` and `clang/Basic/LLVM.h:26` also declare
`namespace llvm` on the way back through those headers.
