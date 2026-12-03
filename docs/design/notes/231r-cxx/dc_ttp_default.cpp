#include "head.h"
template <void *> struct Arg {};
template <class T, template <VT(typename T::X) *> class TT = Arg> struct DT {};
DT<n::S> x;
