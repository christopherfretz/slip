#include "../head.h"
template <class T> constexpr int f(T, int a[sizeof(void_t<typename T::Nope> *)] = nullptr) { return 1; }
constexpr int f(...) { return 2; }
static_assert(f(n::S{}) == 2);
