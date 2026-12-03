#include "head.h"
template <class T, class = VT(typename T::X)> struct CD {};
CD<n::S> x;
