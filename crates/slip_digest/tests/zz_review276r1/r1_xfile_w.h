#pragma once
#define MXH(a) a
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MXH(typename T::X), MXH(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
