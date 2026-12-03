// std: c++20
#include "side.h"
// review-238 Z10: DEPENDENT Function friend, one candidate at the definition
// (`entity` = `acme::v1::h(double)` on both sides), `::acme::h(T)` vs
// `::acme::v1::h(T)`. clang 19 matches per specialization: `S<long>` befriends
// the later `acme::h(long)` on side A and is ill-formed on side B.
namespace acme { inline namespace v1 { int h(double); } }
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int ::acme::v1::h(T);
#else
  friend int ::acme::h(T);
#endif
private:
  static const int p = 1;
};
}
namespace acme { int h(long); }
