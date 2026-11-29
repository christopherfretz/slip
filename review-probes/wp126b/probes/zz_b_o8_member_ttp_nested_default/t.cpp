// std: c++20
#include "side.h"
struct O {
  template<template<class = int> class TT> struct In;
  struct S {
#ifdef B
    template<template<class> class TT> friend struct O::In;
#else
    template<template<class> class TT> friend struct In;
#endif
  };
};
