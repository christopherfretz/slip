// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 4 - anonymous namespace): friend class-template,
// member class-template, and member function friend inside anonymous namespace.
template<class T> struct Box {};
namespace {
namespace sub {
template<class U = int, template<class = long> class TT = Box> class X;
struct M { void f(); };
template<class T> struct O {
  template<class U> struct In;
  template<class W> struct S {
#ifdef B
    template<class U, template<class> class TT> friend class sub::X;
    template<class U> friend struct O::In;
    friend void sub::M::f();
#else
    template<class U, template<class> class TT> friend class X;
    template<class U> friend struct In;
    friend void M::f();
#endif
  };
};
}
}
sub::O<int>::S<char> s;
