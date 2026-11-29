#pragma once
namespace legacy {
struct Dep {};
constexpr int f(Dep) { return 1; }
}
namespace acme {
inline constexpr struct {
  constexpr int operator()(legacy::Dep) const { return 2; }
} f{};
}
