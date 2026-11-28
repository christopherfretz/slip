#pragma once
namespace legacy {
struct Dep {
  int v;
};
constexpr int helper(Dep d) { return d.v; }
}
