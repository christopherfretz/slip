#include "head.h"
template <void *> struct Arg {};
template <class T, template <VT(typename T::X) *> class TT> struct H {};
H<n::S, Arg> h;
