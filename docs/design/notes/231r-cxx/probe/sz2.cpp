#include "../head.h"
template <class T> int rn(T) { return sizeof(void_t<typename T::Nope> *); }
int u = rn(n::S{});
