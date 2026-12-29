#pragma once
#include "dep/lib.h"
namespace app {
inline int scaled(int a, int b, int c) { return a * b + c; }
template <class T> struct Box {
  T m;
  int value(int a, int b) const { return scaled(a, b, this->m); }
};
inline int other() { return 0; }
}
