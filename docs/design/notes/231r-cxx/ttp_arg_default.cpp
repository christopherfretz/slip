#include "head.h"
template <class U, class = VT(typename U::X)> struct Arg2 {};
template <template <class> class TT> struct H2 { TT<n::S> m; };
H2<Arg2> h;
