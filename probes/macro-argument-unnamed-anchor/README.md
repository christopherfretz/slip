# Probe: a dependent qualified call in a macro argument gets no judge offer

Seen on the LLVM `support` target, `llvm/IR/GenericConvergenceVerifierImpl.h`:

```cpp
    Check(llvm::is_contained(LiveTokens, Token), ...);   // line 151, a macro argument
    ...
              return llvm::is_contained(LiveTokens, Token);   // line 227, file text
```

Both calls are dependent and qualified. Line 227 is respelled `mason::is_contained`, but line 151
is left as `llvm::is_contained`, so the judge rejects the image. The site ladder then tries
`wrap`, and at last a hard pin of `GenericConvergenceVerifier` and both `is_contained` overloads.

## The smallest program (`macro/`)

```cpp
// a.h
#include <vector>
namespace llvm {
template <class R, class E> bool is_contained(const R &Range, const E &Element) {
  for (auto &X : Range) if (X == Element) return true;
  return false;
}
} // namespace llvm

// a.cpp
#include "a.h"
#define Check(C) do { if (!(C)) return false; } while (false)
template <class T> bool f(const std::vector<T> &V, T E) {
  Check(llvm::is_contained(V, E));
  return llvm::is_contained(V, E);
}
bool use() { return f(std::vector<int>{1}, 1); }
```

Run it with `SLIP=path/to/slip ./run.sh macro` (site ladders, 4 judge rounds).

- **First map:** both calls are refused with `spell_rejected: anchor_unnamed`. The macro argument's
  claim has `tiers 2` (a macro argument), `macro Check` and no notes. The file-text claim has
  `tiers 1`.
- **Judge pass 1:** the image respells only the file-text call (a.cpp 179..197). The verify pass
  is diagnosed with `a.cpp:4:9: use of undeclared identifier 'llvm'`, which is the `Check` line.
- **Ladder:** element 0 is a `hard_pin` at the `Check` site. Its other rungs are skipped:
  `wrap: no_single_moving_declaration_or_free_cut`, `forwarder: no_cross_side_named_route_or_free_anchor`,
  `old_spelling_alias: route_unknown`, `co_location: no_split_lookup_or_name_family`.
- **Result:** `base_verified`, 0 movers, 1 stayer (`is_contained` is pinned).

## The control (`control/`)

`control/` is the same program with the macro expanded by hand
(`if (!(llvm::is_contained(V, E))) return false;`). Both calls are respelled. The result is
1 mover, verified.

## Where the macro site is dropped

The file-text site has the same `anchor_unnamed` refusal, and it is respelled only through its
judge offer (`Offer::unnamed_reroot`). The macro argument's offer is dropped where judge offers are
taken in (`JudgeOffers::add`). Intake accepts a claim that is not tier 0 only when it carries a
`stringized ` or `admit_argument_trial` note. The note `admit_argument_trial` is set only when
the anchor has an argument offer, and argument offers need one of two things:

- a stringized site (`argument_offer`), or
- an admit-lookup refusal (`rooted_argument_offer`).

Neither holds for a non-stringizing macro such as `Check` with an unresolved (dependent) anchor.
So the site is never proposed, and the ladder records it as `[unedited]` with 0 candidates.

Built at the Slip head `995cf2fd8051` with the Kiln pin `107764d22685`.
