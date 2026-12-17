# K2: exact witness for a using-directive's visibility

- Kiln revision of the run: `833461032d3a18f3000214a1c021e1194c3f64ae` (Kiln 1.4.0+833461032).
- LLVM 19.1.7 (llvmorg-19.1.7), configured with CMake for Linux aarch64,
  `clang++-19`, `-std=c++17`, glibc 2.41 headers (`/usr/include`), Kiln's own
  resource headers (`$KILN/resource/include`).
- Paths: `$LLVM_SRC/` = the `llvm/` directory of the LLVM source tree,
  `$LLVM_SRC/../` = the monorepo root (googletest is under
  `$LLVM_SRC/../third-party`), `$LLVM_BUILD/` = its CMake build tree (generated `.inc` headers live in
  `$LLVM_BUILD/include/llvm/...`), `$KILN/` = a Kiln checkout at the revision
  above. `/usr/include` is the system's.
- Run: Slip `migrate` renaming the root namespace `llvm` -> `mason` over 398
  units (SupportTests + lib/IR closure), closed world, 6 rounds.

## The site

`$LLVM_SRC/unittests/Support/KnownBitsTest.h:20` `using namespace llvm;`
(inside `namespace {` opened at line 18). The refusal range Slip records is
bytes 697..698, the directive's `;` (line 20:21). The same directive is
repeated at `$LLVM_SRC/unittests/Support/KnownBitsTest.cpp:20` (bytes 717..718).
The only unit of the run that reads the header is
`unittests/Support/KnownBitsTest.cpp` (`obs=1`; `unittests/IR/DemandedBitsTest.cpp`
also includes it but is not in this run's units); its command is in
`compile_commands.json`.

Class: `directive_visibility_unknown`. Slip carries the directive into the new
root and must show, for each moved entity the directive's users reach, that the
directive still nominates a namespace that declares it on the correct side.
Today Slip decides this from a sample of nested members that is capped at 8
keys; a truncated sample fails closed and pins every reached mover. Here that
pinned APInt, KnownBits, the `APIntOps` functions, the APInt/KnownBits
operators and the bit.h helpers.

## The key set

`sites.tsv`: every `directive_visibility_unknown` site of the run (9), verbatim.
The KnownBitsTest.h row pins 71 keys and the KnownBitsTest.cpp row 16; pin
rows do not name their site, so `knownbits-pins.tsv` holds the union of both
(87 keys, which equals 71 + 16): the round-1 `directive_visibility_unknown`
pins minus those whose names belong to the other round-1 sites
(MicrosoftDemangleNodes.cpp, Atomic.cpp, GVMaterializer.cpp, AMDGPUMetadata.cpp,
DeltaAlgorithm.cpp). Those, and the round-2/3 sites (TargetParser.cpp,
Chrono.cpp), are in `other-sites-pins.tsv`. Main entities in the KnownBits set:
`llvm::APInt`, `llvm::KnownBits`, `llvm::APIntOps::{smin,smax,umin,umax,abds,abdu,avg*,mulhs,mulhu}`,
`llvm::operator&|^+-*~` over APInt/KnownBits, `llvm::countl_zero`,
`llvm::countr_zero`, `llvm::countl_one`, `llvm::countr_one`, `llvm::has_single_bit`,
`llvm::byteswap`, `llvm::bit_cast`, `llvm::StringRef`, `llvm::Twine`, `llvm::ArrayRef`.

## What Slip needs

An exact witness query instead of a sample: "the first declaration of
namespace N (or a namespace nested in it) before offset X in unit order, and
its side" (Slip supplies the side partition: which openings move and which
stay). With that answer Slip decides each directive exactly, and the 8-key
sample goes away.

pins-explain `site` rows are tab separated: `site`, kind, refusal class,
file, byte lo, byte hi (of the refused token range), the entity the site names
(name or key), `pins=` (keys pinned by the site), `obs=` (units that read the
site), `macro=`, `none=`, `spell=` (spell sub-reason). `pin` rows: `pin`,
entity key, `sites=` (sites that pinned it), `classes=`. Names for keys come
from the run's stay-explain rows. Byte offsets are 0-based into the file as
written; line:col are 1-based.
