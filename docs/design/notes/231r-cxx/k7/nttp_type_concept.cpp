#include "../head.h"
template <class T, void_t<typename T::Nope> *P = nullptr> concept C = true;
static_assert(C<n::S>);
