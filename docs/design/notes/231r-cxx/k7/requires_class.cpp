#include "../head.h"
template <class T> requires (sizeof(void_t<typename T::Nope> *) > 0) struct W {};
W<n::S> w;
