// std: c++26
#include "side.h"
// §6 ExpansionData `count` (WP-802): `==` takes its parameters the other way round, so the test `b != e` is read as `!(e == b)`.
struct End;
struct It { const int *p; constexpr const int &operator*() const { return *p; } constexpr It &operator++() { ++p; return *this; } };
struct End { const int *p; constexpr const int &operator*() const { return *p; } constexpr End &operator++() { ++p; return *this; } };
constexpr long operator-(It a, It b) { return a.p - b.p; }
constexpr long operator-(End a, End b) { return a.p - b.p; }
constexpr It operator+(It i, long n) { return {i.p + n}; }
constexpr End operator+(End i, long n) { return {i.p + n}; }
#ifdef B
constexpr bool operator==(End b, It a) { return a.p == b.p; }
#else
constexpr bool operator==(It a, End b) { return a.p == b.p; }
#endif
struct R { int d[2]; constexpr It begin() const { return {d}; } constexpr End end() const { return {d + 2}; } };
constexpr R r{{1, 2}};
void f() { template for (constexpr int e : r) ; }
