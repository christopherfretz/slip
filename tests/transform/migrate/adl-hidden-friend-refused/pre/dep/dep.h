#pragma once
namespace acme {
namespace sub {
struct DescribeObj {
  template <class T>
  constexpr int operator()(T) const {
    return 99;
  }
};
inline constexpr DescribeObj describe{};
}
}
