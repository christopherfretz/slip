#pragma once
#include "dep/h.h"
namespace legacy {
struct Token { int t; };
constexpr int hash_value(const Token &) { return 2; }
template <class T> constexpr int hash_value(const T &) { return 2; }
}
