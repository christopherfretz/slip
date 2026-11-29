// std: c++20
#include "side.h"
namespace N {
template<template<template<template<class> class> class> class TT> struct X;
template<class V> struct S {
#ifdef B
  template<template<template<template<class = int> class> class> class TT> friend struct N::X;
#else
  template<template<template<template<class> class> class> class TT> friend struct N::X;
#endif
};
S<int> s;
}
