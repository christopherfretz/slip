#pragma once

namespace legacy {
struct C {
  int v;
  explicit C(int x) : v(x) {}
};
inline int operator+(const C &a, const C &b) { return a.v + b.v; }
}
