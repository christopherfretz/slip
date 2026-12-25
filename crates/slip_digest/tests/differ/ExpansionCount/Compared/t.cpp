// std: c++26
#include "side.h"
// §6 ExpansionCount `Compared` (WP-802): no element, so the first test of two class iterators decides.
struct It { const int *p; constexpr const int &operator*() const { return *p; } constexpr It &operator++() { ++p; return *this; } };
constexpr It operator+(It i, long n) { return {i.p + n}; }
constexpr long operator-(It a, It b) { return a.p - b.p; }
constexpr bool operator!=(It a, It b) { return a.p != b.p; }
struct P { int d[2]; constexpr const int *begin() const { return d; } constexpr const int *end() const { return d + 2; } };
struct Q { int d[2]; constexpr It begin() const { return {d}; } constexpr It end() const { return {d + 2}; } };
struct N { int d[2]; constexpr It begin() const { return {d}; } constexpr It end() const { return {d}; } };
constexpr P p{{1, 2}};
constexpr Q q{{1, 2}};
constexpr N n{{1, 2}};
#ifdef B
void f() { template for (constexpr int e : q) ; }
#else
void f() { template for (constexpr int e : n) ; }
#endif
