#pragma once
namespace legacy {
struct Dep {
  int v;
};
constexpr int helper(Dep d) { return d.v; }
}
namespace ext {
struct Ext {
  int v;
};
constexpr int helper(Ext e) { return e.v + 10; }
}
