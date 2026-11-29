#pragma once
namespace legacy {
struct Dep {
  int v;
};
constexpr int cpo_fn(Dep d) { return d.v; }
}
namespace acme {
struct CpoFn {
  template <class T>
  constexpr int operator()(T) const {
    return 2;
  }
};
inline constexpr CpoFn cpo_fn{};
}
