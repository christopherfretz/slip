# Kiln request KO1 — the outcome digest does not see the order of a `const` variable that only a constant expression asks for

- Filed by: WP-1104. Not sent. No cure is asked; it is a stated limit in Slip (`spec/landed/migrate/WP-1104.md` §3).
- Read at Kiln `b8bfcb5d3db7` (Slip's pin)
- Kiln text: `docs/design/wp-6891-outcome-digest.md` §1.3, of an `equal` unit: "At `-O0` the definitions also come in the
  same order: that is what `order.sequence` is for". It does not hold for the implicit instantiations below.

## Minimal C++ repro

The move of `E` from `legacy` to `acme`, C++20:

```cpp
// dep/dep.h
template <class T> struct St { static const int v; };
template <class T> [[gnu::used, gnu::section("tab")]] const int St<T>::v = sizeof(T) == 4 ? 50 : 7;
template <class T> struct W { char c[&St<T>::v ? 1 : 2]; };
namespace acme { int hit(const W<int> &); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
// m.cpp
#include "dep/dep.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
auto *b = &St<long>::v;
int size = sizeof(W<int>);
extern "C" const int __start_tab[];
int main() { return x == 7 ? __start_tab[0] : x; }
```

## Observed

After the move the lookup of `hit` finds `acme::hit` and completes `W<int>` to try it, so `St<int>::v` is instantiated before
`St<long>::v`. Clang 19 emits the two in the other order, at `-O0` and at `-O2`. The program returns 7 before and 50 after, with Clang 19 and
g++ 14. The outcome digest is `equal`.

One change at a time, with what Clang's program returns before and after:

| Form | Clang 19 | Digest |
|---|---|---|
| as above | 7, 50 | **`equal`** |
| `St<long>::v` is asked for by `sizeof(W<long>)` too, not by its name | 7, 50 | **`equal`** |
| `auto *a = &St<int>::v;` is added | 7, 50 | `unknown`, `order of declarations changed` |
| `v` is set at start-up, and the program returns what was set last | 7, 50 | `unknown`, `order of declarations changed`, and `init_order` differs |
| without `int size`: only the image has `St<int>::v` | 7, 50 | `different` |
| `v` is not `const` | 7, 7 | `unknown`, `order of declarations changed` |
| `v` is a static member function in the section | 7, 7 | `unknown`, `order of declarations changed` |

## Expected

The first two forms read `unknown` like the others, or the design names them as outside the claim.
