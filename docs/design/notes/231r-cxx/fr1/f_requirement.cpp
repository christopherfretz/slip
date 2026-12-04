#include "../head.h"
template <class T> concept C = requires { sizeof(VT(typename T::X) *); };
bool b = C<n::S>;
