#include "head.h"
template <class T> struct O2 {
  template <class U> struct I { I(U, VT(typename T::X) * = nullptr) {} };
};
O2<n::S>::I i{1};
