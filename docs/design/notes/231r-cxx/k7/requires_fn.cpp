#include "../head.h"
template <class T> requires (sizeof(void_t<typename T::Nope> *) > 0) constexpr int f(T) { return 1; }
constexpr int f(...) { return 2; }
static_assert(f(n::S{}) == 2);
