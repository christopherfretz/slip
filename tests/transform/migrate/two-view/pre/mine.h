#pragma once
#include "dep/dep.h"
namespace legacy {
namespace sub {
struct Mine {
  Dep d;
  int k;
};
constexpr int combine(const Dep &d, const Mine &m) {
  return dep_val(d.v) + m.d.v + m.k;
}
}
}
