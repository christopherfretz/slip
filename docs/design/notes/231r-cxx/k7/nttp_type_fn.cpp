#include "../head.h"
template <class T, void_t<typename T::Nope> * = nullptr> constexpr int f(T) { return 1; }
constexpr int f(...) { return 2; }
static_assert(f(n::S{}) == 2);
