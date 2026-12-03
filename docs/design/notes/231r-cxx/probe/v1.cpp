#include "../head.h"
template <class T> constexpr void_t<typename T::Nope> *rf(T) { return nullptr; }
constexpr int rf(...) { return 2; }
static_assert(rf(n::S{}) == 2);
