// std: c++20
#include "side.h"
namespace N {
template<template<class> class TT> struct X;
struct S {
#ifdef B
  template<template<template<class> class> class TT> friend struct N::X;
#else
  template<template<class> class TT> friend struct N::X;
#endif
};
}
