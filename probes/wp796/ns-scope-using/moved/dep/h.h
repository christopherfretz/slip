#pragma once
namespace acme {
struct Code { int c; constexpr Code(int v) : c(v) {} };
struct Raw { int r = 5; constexpr operator Code() const { return Code(r); } };
constexpr int hash_value(const Code &) { return 1; }
constexpr int hash_value(const char *) { return 4; }
namespace in { using ::acme::hash_value; template <class T> constexpr int combine(const T &v) {  return hash_value(v); } }
using in::combine;
}
