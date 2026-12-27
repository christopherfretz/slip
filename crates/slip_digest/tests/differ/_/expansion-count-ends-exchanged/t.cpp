// std: c++26
#include "side.h"
// §6 ExpansionData `count` (WP-802): `begin` and `end` exchange their types, so the one `operator==` reads the two variables the other way round. `__end`, which is retired, has the ordinal of its first mention; an entry never mentions two such variables for the first time.
struct End;
struct It { const int *p; constexpr const int &operator*() const { return *p; } constexpr It &operator++() { ++p; return *this; } };
struct End { const int *p; constexpr const int &operator*() const { return *p; } constexpr End &operator++() { ++p; return *this; } };
constexpr long operator-(It a, It b) { return a.p - b.p; }
constexpr long operator-(End a, End b) { return a.p - b.p; }
constexpr It operator+(It i, long n) { return {i.p + n}; }
constexpr End operator+(End i, long n) { return {i.p + n}; }
constexpr bool operator==(It a, End b) { return a.p == b.p; }
#ifdef B
struct R { int d[2]; constexpr End begin() const { return {d}; } constexpr It end() const { return {d + 2}; } };
#else
struct R { int d[2]; constexpr It begin() const { return {d}; } constexpr End end() const { return {d + 2}; } };
#endif
constexpr R r{{1, 2}};
void f() { template for (constexpr int e : r) ; }
