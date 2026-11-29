#pragma once
namespace acme {
constexpr int size(int) { return 0; }
}
namespace legacy {
struct Base {
  virtual constexpr int f() const { return 1; }
  virtual ~Base() = default;
};
}
