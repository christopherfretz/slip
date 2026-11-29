#pragma once
namespace legacy {
struct Dep {};
constexpr int tag(Dep) { return 1; }
}
namespace acme {
struct TagObj {
  template <class T>
  constexpr int operator()(T) const {
    return 2;
  }
};
inline constexpr TagObj tag{};
}
