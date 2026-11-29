#pragma once
namespace N {
struct P {
  int v;
};
constexpr bool operator==(P a, P b) { return a.v == b.v; }
}
namespace acme {
struct Q {};
constexpr bool operator==(Q, Q) { return true; }
}
