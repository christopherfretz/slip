#include "side.h"
// WP-219 T5 (ledger row 54): a namespace-scope structured binding whose
// initialiser is dynamic is emitted unreferenced, and so is a tuple-like
// binding's holding variable (clang 19: `_ZDC1x1yE`, `_ZDC1zE` and `z`
// are defined in the object).
struct P { int a, b; };
P mk();
auto [x, y] = mk();
namespace std { template <class T> struct tuple_size; template <unsigned long I, class T> struct tuple_element; }
struct Q { int a; template <unsigned long I> int get() const { return a; } };
template <> struct std::tuple_size<Q> { static constexpr unsigned long value = 1; };
template <> struct std::tuple_element<0, Q> { using type = int; };
Q mq();
auto [z] = mq();
