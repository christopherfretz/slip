#include "../head.h"
struct W { template <class T> explicit(sizeof(void_t<typename T::Nope> *) > 0) W(T) {} };
W w{n::S{}};
