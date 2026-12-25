// std: c++26
#include "side.h"
// §6 ExpansionData `count` (WP-802): the elements are counted with another `!=`; nothing else that the statement holds names one.
struct It { const int *p; constexpr const int &operator*() const { return *p; } constexpr It &operator++() { ++p; return *this; } };
struct End { const int *p; constexpr operator It() const { return {p}; } };
struct R { int d[2]; constexpr It begin() const { return {d}; } constexpr End end() const { return {d + 2}; } };
constexpr It operator+(It i, long n) { return {i.p + n}; }
constexpr long operator-(It a, It b) { return a.p - b.p; }
constexpr bool operator!=(It a, It b) { return a.p != b.p; }
#ifdef B
constexpr bool operator!=(It a, End b) { return a.p != b.p; }
#endif
constexpr R r{{1, 2}};
void f() { template for (constexpr int e : r) ; }
