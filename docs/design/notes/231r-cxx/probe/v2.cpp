#include "../head.h"
template <class T> constexpr int rf(T, void_t<typename T::Nope> * = nullptr) { return 1; }
constexpr int rf(...) { return 2; }
static_assert(rf(n::S{}) == 2);
