#pragma once
#include "dep/d.h"
namespace legacy {
int h(long); int h(double);
template <class T> struct S { friend int ::legacy::h(T); private: static const int p = 1; };
struct Other {};
}
