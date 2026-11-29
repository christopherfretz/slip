#pragma once
namespace legacy {
struct Dep {
  int v;
};
constexpr int take_dep(Dep d) { return d.v; }
}
