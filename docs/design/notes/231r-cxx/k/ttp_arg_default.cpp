#include "../head.h"
template <class U, class = void_t<typename U::X>> struct Arg2 {};
template <template <class> class TT> struct H2 { TT<n::S> m; };
H2<Arg2> h;
