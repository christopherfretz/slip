#pragma once
#include "dep/dep.h"
namespace acme {
namespace sub {
struct Mine {
  legacy::sub::Dep d;
  int k;
};
constexpr int combine(const legacy::sub::Dep &d, const Mine &m) {
  return legacy::sub::dep_val(d.v) + m.d.v + m.k;
}
}
}
