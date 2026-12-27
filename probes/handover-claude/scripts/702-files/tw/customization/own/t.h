#pragma once
namespace pub { template <class T> int describe(const T &) { return 1; } struct Cpo { template <class T> int operator()(const T &t) const { return describe(t); } }; inline constexpr Cpo call{}; }
namespace legacy {
struct Arg { int v; };
inline int describe(const Arg &a) { return a.v; }
inline int beside() { return 3; }
}
