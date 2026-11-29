#include "side.h"
// WP-126 FR3 variant: every shape of the class, the friends written in an
// included file, requalified (side B qualifies the friend's name).
template<class T> concept C = sizeof(T) > 0;
namespace old { using I = int; }
namespace N {
constexpr int K = 3;
template<class T> requires C<T> void f1(T);
template<C T> void f2(T);
template<int n = K> class X1;
template<old::I v> class X2;
template<class T> void f3(T) requires C<T>;
template<class U> requires C<U> class X3;
struct S {
#define PART 1
#include "fr.h"
#undef PART
};
template<class V> struct O {
  template<class W> struct T {
#define PART 2
#include "fr.h"
#undef PART
  };
};
O<int>::T<long> t;
}
