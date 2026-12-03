#include "../head.h"
template <class T> struct W { int m() noexcept(sizeof(void_t<typename T::Nope> *) > 0) { return 0; } };
int u = W<n::S>{}.m();
