// std: c++20
#include "side.h"
// WP-211 follow-up (WB1 bug class, explicit specialization): template<> class S<int>
// takes the resolved (!DEPENDENT) branch; inline N::I::peek before direct N::peek;
// clang++-19 befriends N::peek for A and N::I::peek for B.
namespace N {
inline namespace I {
  template<class T> int peek(const T &);
}
template<class T> int peek(const T &);
template<class V> class S;
template<> class S<int> {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
