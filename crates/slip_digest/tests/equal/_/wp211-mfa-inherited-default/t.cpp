// std: c++20
#include "side.h"
// WP-211 FR1 (R1 note): namespace class template has a default template argument;
// friend redeclaration carries no defaults, so defaults are never scanned in friend_form.
namespace N {
constexpr int K = 3;
template<int A = K> struct X {};
struct S {
#ifdef B
  template<int A> friend struct N::X;
#else
  template<int A> friend struct X;
#endif
};
}
