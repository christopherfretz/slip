// std: c++20
#include "side.h"
#define HEAD template<template<template<class> class> class TT>
namespace N {
HEAD struct X;
template<class V> struct S {
#ifdef B
  HEAD friend struct N::X;
#else
  HEAD friend struct X;
#endif
};
S<int> s;
}
