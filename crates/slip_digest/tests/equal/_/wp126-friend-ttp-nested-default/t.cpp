// std: c++20
#include "side.h"
// WP-126 FR2 (MF, probe q2_ttp_nested_default): a default argument on a nested
// template-template-parameter head of a qualified friend class template must
// not change the digest (nested TTP heads written in key form).
namespace N { template<template<class> class TT> class X; }
struct S {
#ifdef B
  template<template<class = int> class TT> friend class N::X;
#else
  template<template<class> class TT> friend class N::X;
#endif
};
