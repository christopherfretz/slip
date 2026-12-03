#include "../head.h"
template <class T> struct O2 {
  template <class U> struct I { I(U, void_t<typename T::Nope> * = nullptr) {} };
};
O2<n::S>::I i{1};
