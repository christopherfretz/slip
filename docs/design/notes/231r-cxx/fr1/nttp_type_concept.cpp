#include "../head.h"
template <class T, VT(typename T::X) *P = nullptr> concept C = true;
static_assert(C<n::S>);
