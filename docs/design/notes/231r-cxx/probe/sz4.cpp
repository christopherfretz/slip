#include "../head.h"
template <class T> auto rf(T) -> char (*)[sizeof(void_t<typename T::Nope> *)];
int rf(...);
static_assert(sizeof(rf(n::S{})) == sizeof(int));
