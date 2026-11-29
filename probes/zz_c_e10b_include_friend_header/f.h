namespace N {
template<class V> struct S {
#ifdef B
  template<template<template<class> class> class TT> friend struct N::X;
#else
  template<template<template<class> class> class TT> friend struct X;
#endif
};
}
