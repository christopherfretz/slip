#include "../head.h"
template <class T> concept C = sizeof(VT(typename T::X) *) > 0;
bool b = C<n::S>;
