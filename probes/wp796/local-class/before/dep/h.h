#pragma once
namespace acme {
struct Code { int c; constexpr Code(int v) : c(v) {} };
struct Raw { int r = 5; constexpr operator Code() const { return Code(r); } };
constexpr int hash_value(const Code &) { return 1; }
constexpr int hash_value(const char *) { return 4; }
template <class T> int combine(const T &v) { using ::acme::hash_value; struct L { static int f(const T &x) { return hash_value(x); } }; return L::f(v); }
}
