#include "side.h"
// §4.6 ArgView `Pack`: pack of one element <int> against non-pack <int>.
#ifdef B
template <class T> struct X {};
template struct X<int>;
#else
template <class... Ts> struct X {};
template struct X<int>;
#endif
