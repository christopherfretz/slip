#include "../head.h"
template <class T> constexpr void_t<typename T::Nope> *f(T) { return nullptr; }
constexpr int f(...) { return 2; }
static_assert(f(n::S{}) == 2);
