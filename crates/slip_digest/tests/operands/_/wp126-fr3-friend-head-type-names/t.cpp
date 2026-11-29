#include "side.h"
// WP-126 FR3 (MF1, probe r2): a name inside a non-type parameter's written
// type (`decltype(n)`) is written by the type, not by an expression of the
// head, so the friend's head does not meet it: both sides write it in the
// friend's operand unit (its row is the friend's on both sides), and
// `N::X`'s own head writes its own.
namespace N {
template<int n, decltype(n)* p> struct X;
struct S {
#ifdef B
  template<int n, decltype(n)* p> friend struct N::X;
#else
  template<int n, decltype(n)* p> friend struct X;
#endif
};
}
