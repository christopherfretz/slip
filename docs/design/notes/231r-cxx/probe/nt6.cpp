#include "../head.h"
template <class T, void_t<typename T::Nope> * = nullptr> constexpr int rf(T) { return 1; }
constexpr int rf(...) { return 2; }
static_assert(rf(n::S{}) == 2);
