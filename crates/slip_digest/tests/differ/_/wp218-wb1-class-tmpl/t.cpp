#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (retired row 7, WB1 variants): clang 19 befriends the inline
// namespace's entity on the qualified side and the direct one on the
// unqualified side (access checked with clang 19 and Kiln 76435783a).
namespace N { inline namespace I { template <class T> int peek(const T &); } template <class T> int peek(const T &);
template <class U> class S { static constexpr int secret = 7;
#ifndef B
  template <class T> friend int N::peek(const T &);
#else
  template <class T> friend int peek(const T &);
#endif
}; template class S<int>; }
