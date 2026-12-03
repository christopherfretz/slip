#include "../head.h"
template <class T> struct W { static constexpr bool b = noexcept(void_t<typename T::Nope>()); };
bool u = W<n::S>::b;
