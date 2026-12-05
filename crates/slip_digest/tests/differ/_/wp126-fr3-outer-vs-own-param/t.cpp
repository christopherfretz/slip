// std: c++20
#include "side.h"
// WP-126 FR3 (SF2, probe d03; kills M2): an outer parameter `T` against the head's own `U`
// in a non-type parameter's type: the own/outer flag of `templ::write_head_depth`.
// Uninstantiated `S<T>` is valid C++20 on both sides (clang++-19 and Kiln 41741ec90).
namespace N {
template<class U, U v> struct X;
template<class T> struct S {
#ifdef B
  template<class U, T v> friend struct N::X;
#else
  template<class U, U v> friend struct N::X;
#endif
};
}
