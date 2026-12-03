#include "../head.h"
template <void *> struct Arg {};
template <class T, template <void_t<typename T::Nope> *> class TT = Arg> struct DT {};
DT<n::S> x;
