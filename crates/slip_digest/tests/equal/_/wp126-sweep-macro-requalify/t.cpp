// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 2 - macro expansion equal): friend class-template
// (with TTP nested default + requires) and member-friend expanded via macros stay equal
// on requalification.
template<class T> struct Box {};
#define FRIEND_CLS(QUAL) template<class U, template<class = int> class TT> requires (sizeof(U) > 0) friend class QUAL
#define FRIEND_MEM(QUAL) template<class T> friend int QUAL(T&)
namespace N {
template<class U = int, template<class = long> class TT = Box>
  requires (sizeof(U) > 0)
class X;
template<class T> struct Host { int f(T&); };
template<class V> struct S {
#ifdef B
  FRIEND_CLS(N::X);
  FRIEND_MEM(N::Host<T>::f);
#else
  FRIEND_CLS(X);
  FRIEND_MEM(Host<T>::f);
#endif
};
}
N::S<int> s;
