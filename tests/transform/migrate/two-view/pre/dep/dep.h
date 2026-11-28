#pragma once
namespace legacy {
namespace sub {
struct Dep {
  int v;
};
constexpr int dep_val(const Dep &d) { return d.v; }
}
}
