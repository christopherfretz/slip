// std: c++20
#include "side.h"
// WP-126 FR2 (MF, probe o8): requalifying a friend member class template whose
// template-template parameter has a nested default argument must stay equal
// (nested TTP heads written in key form).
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
