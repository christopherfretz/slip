// std: c++20
// errors: yes
#include "side.h"
// WP-211 FR1 (Q4 matrix udir): using namespace M in N; B is ill-formed in clang++-19
// (accepted by Kiln K-d), Slip fails closed so the pair differs.
// WP-218: Kiln WP-3799/WP-3806 fixed K-d at `76435783a`: Kiln now rejects the
// qualified friend as clang-19 does ("friend declaration of 'peek' does not match
// any declaration in namespace 'N'"), so that side has an error and its invalid
// friend is indeterminate. A differ pair names an `indeterminate` unit on both
// sides, so the pair became this indeterminate test of side A, the qualified
// friend (`differ/_/wp211-q4-using-directive-differs` until WP-218).
namespace M {
template<class T> int peek(const T &);
}
namespace N {
using namespace M;
template<class V> class S {
#ifndef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
