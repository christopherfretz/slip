#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (retired row 7, WB1 variants): clang 19 befriends the inline
// namespace's entity on the qualified side and the direct one on the
// unqualified side (access checked with clang 19 and Kiln 76435783a).
namespace N { inline namespace I { int g(int); } int g(int);
class S { static constexpr int secret = 7;
#ifndef B
  friend int N::g(int);
#else
  friend int g(int);
#endif
}; }
