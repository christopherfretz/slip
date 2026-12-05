#include "../head.h"
template <class T, int N = sizeof(void_t<typename T::Nope> *)> constexpr int rf(T) { return 1; }
constexpr int rf(...) { return 2; }
static_assert(rf(n::S{}) == 2);
