#include "dep/dep.h"
#include "fwd.h"
template <typename A, typename B>
struct Same {
  static constexpr bool value = false;
};
template <typename T>
struct Same<T, T> {
  static constexpr bool value = true;
};
static_assert(Same<decltype(acme::OwnedClass::p), legacy::DepClass *>::value);
