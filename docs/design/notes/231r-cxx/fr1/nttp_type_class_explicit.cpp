#include "../head.h"
template <class T, VT(typename T::X) *P> struct C {};
C<n::S, nullptr> c;
