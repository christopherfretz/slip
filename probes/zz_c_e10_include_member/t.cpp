// std: c++20
#include "side.h"
#include "o.h"
template<class T> template<class V> struct O<T>::S {
#ifdef B
  template<class U, template<class> class TT> friend struct O::In;
#else
  template<class U, template<class> class TT> friend struct In;
#endif
};
O<int>::S<long> s;
