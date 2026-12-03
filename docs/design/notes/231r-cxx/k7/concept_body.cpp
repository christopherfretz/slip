#include "../head.h"
template <class T> concept C = sizeof(void_t<typename T::Nope> *) > 0;
static_assert(!C<n::S>);
