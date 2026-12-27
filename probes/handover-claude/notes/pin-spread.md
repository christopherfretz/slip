# One pinned friend splits a class from its operators (seen in the C++23 closure of #496)

Written 2026-12-25. Data: `pin-spread-data.txt` beside this file, copied from the closure's store. The store itself is gone.
No migration of a small program was run yet.

## The mechanism (read from the run's own rows, no longer a guess)
1. Image 2: verify accepts all 398 readers. The comparison holds 81. It names 27 units and pins them.
2. One of them is `hash_value(const APInt &)`, named by APInt.cpp alone, for the symbol
   `hash_combine_range_impl<unsigned long>`. g++ writes the condition in its name with other bytes than Clang.
3. `APInt` declares that function as a friend (APInt.h:544), so the class stays
   (`S7 dependent_to_primary llvm::APInt via=1:llvm::hash_value(const llvm::APInt &)`). 103 of the
   151 units that stay in plan 2 hang on this pin; `hash_value(APFloat)` has 9, `IEEEFloat`'s 5.
4. The free operators of `APInt` do NOT stay. They move, and ADL from the class that stayed no longer
   finds them: APInt.h:1755 `return -(*this);` in 142 readers, APSInt.h:237-298 in 83.
5. The plan knows it: rows `adl_reach_lost`, 36 functions with `from=llvm::APInt`. With site
   ladders such a row is a report and no stay (WP-466: "It cannot trigger a repair").
6. Verify rejects 318 readers in image 3 and never fewer than 316 later. The run ends
   `pass_abandoned`, 0 of 7,698.

Not traced: the other families of image 3 (`hash_value` at ArrayRef.h:582 in 139 readers,
`BitmaskEnumDetail` 79-84, format providers 52), and which definition ended the run.
That `BitmaskEnumDetail` comes from the same pin is not claimed.

## Figures by plan (unique keys)
| plan | images | units that stay | pins | functions cut off from a class that stays |
|---|---|---|---|---|
| 1 | 1, 2 | 10 | 0 | 1 |
| 2 | 3, 4 | 151 | 27 | 70 |
| 3 | 5, 6 | 168 | 30 | 70 |
| 4 | 7, 8 | 170 | 32 | 70 |
| 5 | 9, 10 | 172 | 34 | 70 |
| 6 | 11, 12 | 173 | 35 | 148 |
| 7 | 13, 14 | 176 | 38 | 147 |
| 8 | 15, 16 | 901 | 66 | 153 |
| 9 | 17, 18 | 912 | 70 | 153 |
| 10 | 19, 20 | 913 | 71 | 153 |
| 11 | 21, 22 | 1,168 | 312 | 163 |
| 12 | 23, 24 | 1,178 | 321 | 164 |
| 13 | none | all | 485 | |

Last column: functions with an `adl_reach_lost` row and no stay row of their own (with those that
also stay: 82 in plan 2). Trap: counting every row of `stay-explain.N` as a stay gives
254, 271, ... 1,535, which is wrong.

## What is in pin-spread-data.txt
All 485 pins (key, image, reason, name); `stay-explain.1` and `.2` whole, keys cut to 12 digits;
the most frequent rejections of images 1, 2, 3, 4 and 15 (there counted from 0) with file and line.

## Open: the cure
Candidate: the fold's own `adl_reach_lost` list becomes a proposal, "this function stays with its
class", judged like any other. Not decided. The comparison is not to be loosened for it. The names
that GCC writes take away this pin, but any other pinned friend can do the same.

## The first program (no slip run yet; it compiles and returns 0 with g++ 13 and clang++ 22 at C++23)
C++23, g++ 13 with libstdc++ 13, front end at level 22. Three readers, one header.

```cpp
// num.h
#pragma once
namespace llvm {
class Num;
inline Num operator-(Num);
int hash_value(const Num &);
class Num {
  int v;
public:
  explicit Num(int x) : v(x) {}
  int get() const { return v; }
  void flip() { v = -v; }
  Num abs() const { if (v < 0) return -(*this); return *this; }
  friend int hash_value(const Num &);
};
inline Num operator-(Num n) { n.flip(); return n; }
inline int other(int x) { return x + 1; }
}
// a.cpp
#include "num.h"
int llvm::hash_value(const Num &n) { return n.v * 31; }
int a() { return hash_value(llvm::Num(2)); }
// b.cpp
#include "num.h"
int b() { return (-llvm::Num(3)).get() + llvm::other(1); }
// c.cpp
#include "num.h"
int a(); int b();
int main() { return a() == 62 && b() == -1 && llvm::Num(-4).abs().get() == 4 ? 0 : 1; }
```

Policy file, one line: `stay llvm::hash_value(const llvm::Num &)`. Run `migrate run --policy <file>
--from llvm --to mason --judged-control`, and once without the policy (all must move, exit code of
the program 0).

- Expected today: `Num` stays, `operator-(Num)` moves, `adl_reach_lost` names it, and all three readers
  are rejected in the first image at `-(*this)`. Whether later images repair it is open: if they do in the
  small program, find what differs in the closure before any fix.
- Wanted: `hash_value`, `Num` and `operator-(Num)` stay, `other` moves, the image is published
  and the program still returns 0.
- Second step: the same without the policy, with the pin made by the comparison: `hash_value` in a.cpp
  then calls a template with `std::enable_if_t<trait<T>::value, int>` in its signature,
  the trait in the same namespace (g++ writes `srNS..`, Clang `sr..`).
- Check first that a policy stay behaves like the judge's pin (row `S6 pin`).

Two drafts hold the same question from other sides, both not started: **WP-795** (a type stays with a function found through it, as a proposal that is given back; its dependency #477 has landed; programs on `probes/review-566r2`) and **WP-767** (which entity a finding is ABOUT). This mechanism, these two and #492, #498, #499 ask one question about the engine's proposal loop and are best designed together.
