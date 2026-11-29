#pragma once
namespace acme {
struct Q {
  int v;
};
constexpr Q operator+(Q a, Q b) { return {a.v + b.v}; }
}
