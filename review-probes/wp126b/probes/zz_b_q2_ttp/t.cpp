// std: c++20
#include "side.h"
namespace N { template<template<class> class TT> class X; }
struct S {
#ifdef B
  template<template<class, class> class TT> friend class N::X;
#else
  template<template<class> class TT> friend class N::X;
#endif
};
