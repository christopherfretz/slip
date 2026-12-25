#pragma once
namespace legacy {
struct Code { int c; };
struct Token { int t; };
constexpr int hash_value(const Code &) { return 1; }
template <class T> constexpr int combine(const T &v) { using ::legacy::hash_value; return hash_value(v); }
constexpr int hash_value(const Token &) { return 2; }
}
