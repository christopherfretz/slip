#include "../head.h"
template <class T> struct W { constexpr int m() requires (sizeof(void_t<typename T::Nope> *) > 0) { return 1; } constexpr int m(...) { return 2; } };
static_assert(W<n::S>{}.m() == 2);
