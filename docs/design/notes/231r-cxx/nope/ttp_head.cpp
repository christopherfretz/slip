#include "../head.h"
template <void *> struct Arg {};
template <class T, template <void_t<typename T::Nope> *> class TT> struct H {};
H<n::S, Arg> h;
