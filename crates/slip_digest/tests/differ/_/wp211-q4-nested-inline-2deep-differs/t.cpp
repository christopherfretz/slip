// std: c++20
#include "side.h"
// WP-211 FR1 (WA-1 bug class): 2-level nested inline namespace N::I1::I2::peek + direct N::peek.
namespace N {
inline namespace I1 { inline namespace I2 {
  template<class T> constexpr int peek(const T &);
} }
template<class T> constexpr int peek(const T &);
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T &);
#else
  template<class T> friend constexpr int peek(const T &);
#endif
};
}
#ifdef CHECK
namespace N { inline namespace I1 { inline namespace I2 {
  template<class T> constexpr int peek(const T &) {
    if constexpr (requires { ::N::S<T>::secret; }) return 1; else return 0;
  }
} } }
#ifdef B
static_assert(N::I1::I2::peek(0) == 1);
#else
static_assert(N::I1::I2::peek(0) == 0);
#endif
#endif
