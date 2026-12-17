#pragma once
#include "dep/d.h"
namespace legacy {
inline int h(long) { return 1; } inline int h(double) { return 2; }
template <class T> struct S { friend int ::legacy::h(T); private: static const int p = 1; };
struct Other {};
}
