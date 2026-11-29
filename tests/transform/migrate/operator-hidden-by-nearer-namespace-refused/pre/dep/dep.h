#pragma once
namespace N {
struct P {
  int v;
};
}
constexpr bool operator==(N::P a, N::P b) { return a.v == b.v; }
namespace acme {
struct Q {};
constexpr bool operator==(Q, Q) { return true; }
}
