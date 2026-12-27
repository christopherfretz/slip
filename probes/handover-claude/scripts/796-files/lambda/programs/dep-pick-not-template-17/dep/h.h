#pragma once
namespace acme {
template <bool> struct when {};
template <> struct when<true> { using type = int; };
struct Z {}; constexpr int pick(Z, int) { return 2; }
}
