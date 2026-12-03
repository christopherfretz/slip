#include "head.h"
template <class T, class = VT(typename T::X)> struct RD;
template <class T, class> struct RD {};
RD<n::S> x;
