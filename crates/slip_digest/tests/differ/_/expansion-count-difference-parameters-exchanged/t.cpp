// std: c++26
#include "side.h"
// §6 ExpansionData `count` (WP-802): `operator-` exchanges its two parameters of one type; the statement selects the same function, whose own unit differs.
struct End;
struct It { const int *p; constexpr const int &operator*() const { return *p; } constexpr It &operator++() { ++p; return *this; } };
struct End { const int *p; constexpr const int &operator*() const { return *p; } constexpr End &operator++() { ++p; return *this; } };
#ifdef B
constexpr long operator-(It b, It a) { return a.p - b.p; }
#else
constexpr long operator-(It a, It b) { return a.p - b.p; }
#endif
constexpr long operator-(End a, End b) { return a.p - b.p; }
constexpr It operator+(It i, long n) { return {i.p + n}; }
constexpr End operator+(End i, long n) { return {i.p + n}; }
constexpr bool operator!=(It a, It b) { return a.p != b.p; }
struct R { int d[2]; constexpr It begin() const { return {d}; } constexpr It end() const { return {d + 2}; } };
constexpr R r{{1, 2}};
void f() { template for (constexpr int e : r) ; }
