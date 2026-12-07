#include "side.h"
// Probe - a template template argument of the written conversion target.
template<template<class> class> using void_tt = void;
struct S { operator void*(); };
template<class T> void observe(S s) {
#ifdef B
  (void)s.operator void_tt<T::template missing>*();
#else
  (void)s.operator void_tt<T::template conv>*();
#endif
}
