#include "side.h"
// WP-126 FR3 variant: every shape of the class, each friend written by its
// own macro invocation, requalified (side B qualifies the friend's name).
template<class T> concept C = sizeof(T) > 0;
namespace old { using I = int; }
#ifdef B
#define Q(n) ::N::n
#else
#define Q(n) n
#endif
#define FN_REQ template<class T> requires C<T> friend void Q(f1)(T)
#define FN_CON template<C T> friend void Q(f2)(T)
#define CL_DEF template<int n> friend class Q(X1)
#define CL_ALIAS template<old::I v> friend class Q(X2)
#define FN_TRAIL template<class T> friend void Q(f3)(T) requires C<T>
#define CL_REQ template<class U> requires C<U> friend class Q(X3)
namespace N {
constexpr int K = 3;
template<class T> requires C<T> void f1(T);
template<C T> void f2(T);
template<int n = K> class X1;
template<old::I v> class X2;
template<class T> void f3(T) requires C<T>;
template<class U> requires C<U> class X3;
struct S {
  FN_REQ;
  FN_CON;
  CL_DEF;
  CL_ALIAS;
  FN_TRAIL;
};
template<class V> struct O {
  template<class W> struct T {
    CL_REQ;
  };
};
O<int>::T<long> t;
}
