// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 1 - #include): primary templates declared in
// header, befriending class templates in main .cpp requalifying class-template,
// member class-template (nested depth + TTP default + requires), and member friend.
#include "decl.h"
namespace N {
template<class V> struct S {
#ifdef B
  template<class U, template<class> class TT> requires (sizeof(U) > 0) friend class N::X;
  friend int N::Helper::f(int);
#else
  template<class U, template<class> class TT> requires (sizeof(U) > 0) friend class X;
  friend int Helper::f(int);
#endif
};
template<class T>
template<class V>
struct O<T>::S {
#ifdef B
  template<class U> friend struct O::In;
#else
  template<class U> friend struct In;
#endif
};
}
N::S<int> s;
N::O<int>::S<long> os;
