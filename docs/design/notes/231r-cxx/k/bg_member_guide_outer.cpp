#include "../head.h"
template <class T> struct O {
  template <class U> struct I { I(U, void *) {} };
  template <class U> I(U, void_t<typename T::X> *) -> I<U>;
};
O<n::S>::I i{1, nullptr};
