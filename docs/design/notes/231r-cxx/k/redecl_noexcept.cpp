#include "../head.h"
template <class T> int rn(T) noexcept(sizeof(void_t<typename T::X> *) > 0);
template <class T> int rn(T) noexcept(sizeof(void_t<typename T::X> *) > 0) { return 0; }
int u = rn(n::S{});
