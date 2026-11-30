// std: c++20
#include "side.h"
// WP-211 follow-up (WB1 variant, member function friend): requalifying Helper::peek /
// Helper::g to N::Helper::peek / N::Helper::g in plain class S stays equal even when
// an unrelated inline namespace N::I::peek exists, because the qualifier ends in a
// class (not a namespace) and pure_namespace_nns returns None.
namespace N {
inline namespace I {
  template<class T> int peek(const T &);
}
struct Helper {
  template<class T> int peek(const T &);
  int g(int);
};
class S {
#ifdef B
  template<class T> friend int N::Helper::peek(const T &);
  friend int N::Helper::g(int);
#else
  template<class T> friend int Helper::peek(const T &);
  friend int Helper::g(int);
#endif
};
}
