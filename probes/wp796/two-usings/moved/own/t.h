#pragma once
#include "dep/h.h"
namespace acme {
struct Token { int t; };
constexpr int hash_value(const Token &) { return 2; }
constexpr int twist(const Token &) { return 3; }
}
