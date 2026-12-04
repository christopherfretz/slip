#include "head.h"
#define PARM(t) void_t<typename t::X> *P
template <class T, class Q, void *P> struct W {};
template <class T, PARM(T)> struct W<T, int, P> { static constexpr int v = 1; };
int u = W<n::S, int, nullptr>::v;
