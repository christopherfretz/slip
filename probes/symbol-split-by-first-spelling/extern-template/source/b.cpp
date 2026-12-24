#include "k.h"
namespace legacy { namespace md {
template <class X> std::enable_if_t<detail::Info<X>::value == 4, int> kas(int m) { return 100 + m; }
template std::enable_if_t<detail::Info<int>::value == 4, int> kas<int>(int);
} }
