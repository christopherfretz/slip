# Probe: a kept `using namespace llvm;` whose namespace is opened only by a judge alias

Seen on the LLVM `support` target, in 15 `.cpp` files such as `lib/Support/BlockFrequency.cpp` and
`lib/Support/KnownBits.cpp`:

```cpp
#include "llvm/Support/BlockFrequency.h"   // every included header moves whole to mason
...
using namespace llvm;                      // line 19
```

Every header these files include moves completely, so the map writes `using namespace ::mason;`
(claim `replace`, pieces `::` + `mason`, tier 1). A generated file (`IntrinsicImpl.inc`) spells
`llvm::StringLiteral`, so the judge adds the old-spelling alias
`namespace llvm { using ::mason::StringLiteral; }` at the end of `StringRef.h`, which every one of
these files includes. Once that alias is in the image, `llvm` exists again and the respelled directive
is refuted (`Added using_directive: does not name llvm`). The judge then offers a `directive_pair`
(keep `using namespace llvm;`, insert `using namespace ::mason;` after it). The kept half names
`llvm`, and in these readers the alias is the only opening of `llvm`. In each image built without the
alias (an isolated trial of the pairs; later passes after the alias element became `unavailable`),
the reader fails with `expected namespace name` at the kept `llvm`. In the corpus these sites
ended as hard pins at the directive, which pinned every key looked up through it.

## The smallest program (`case/`)

```cpp
// src/a.h (owned, moves whole)
namespace llvm {
struct Lit { const char *S; };
struct X { int V; };
} // namespace llvm

// gen/g.inc (generated, --rebuilt: the old spelling cannot be edited)
static const llvm::Lit Names[] = {{"a"}, {"b"}};

// src/b.cpp
#include "a.h"
#include "g.inc"
const char *name(int I) { return Names[I].S; }

// src/a.cpp
#include "a.h"

using namespace llvm;

int f() { X Y{1}; return Y.V; }
```

Run it with `SLIP=path/to/slip ./run.sh case` (site ladders, 4 judge rounds). It prints each judge
pass from the round records:

- **Pass 1:** `a.cpp` is `using namespace mason;`. `b.cpp` fails at `g.inc 13..17`:
  `use of undeclared identifier 'llvm'`. The ladder makes element 0, an `old_spelling_alias`
  (`namespace llvm { using ::mason::Lit; }`, inserted in `a.h`).
- **Pass 2 (trial of element 0):** the alias is in `a.h`. `a.cpp 32..36` is refuted with two findings,
  `Removed` and `Added ... does not name llvm`. The ladder makes element 1, a `directive_pair`.
- **Pass 3 (trial of element 1):** `a.cpp` is `using namespace llvm; using namespace ::mason;`, but the
  image leaves out the alias (element 0 is parked while element 1 is tried alone). `a.cpp 32..36` fails
  with `expected namespace name` (`diagnostic, unedited`), and `g.inc` fails again. Element 1 is
  `refuted`.
- **Pass 4:** the alias and the pair are both in the image. The final image is `verified`, with 2 movers.

The toy recovers in pass 4 because its alias element is accepted. In the corpus the alias element
became `unavailable` after its own trial, so the next images kept the pairs without the alias and the
directive sites went to hard pins. The toy shows the step that is the same in both: a pair whose kept
half needs an opening that only a separate alias element provides, judged in an image without that
alias.

## The control (`control/`)

`control/` is the same program, except that `a.cpp` also includes a read-only header
`ro/keep.h` (`namespace llvm { struct Keep; }`) before the directive, so `llvm` stays open in that
reader whatever happens to the alias. The map writes the pair at once
(`using namespace llvm; using namespace ::mason;`). Pass 1 fails only in `g.inc`, pass 2 adds the
alias, and the final image is `verified`. There is no `expected namespace name`, and no
`directive_pair` element.

## Stage and cause

The stage is the site ladder's directive handling between judge passes. The map's choice (respell the
directive) is right for the map's image, where nothing opens `llvm`. The judge's alias repair then
opens `llvm` in every reader that includes the alias's header. The pair that answers the resulting
finding is not tied to the alias. Nothing records that the kept `using namespace llvm;` is valid only
while that alias is in the image, so the pair is tried, or kept, in images without the alias. A
`directive_retarget` nomination is not made at these sites. The diagnostic falls on the original half
of an inserted pair, which `pair_miss` counts as a missing-view vote for the pair. The site is also an
ordinary ladder site with a proposed rung (base plus `replace ::mason`), and nominations skip such
sites. A retarget would also only offer `::mason` again, the rung already refuted in pass 2.
