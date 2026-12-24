#include "dep/d.h"
namespace legacy { struct S { }; int hit(const K<int> &); struct E { int v; using Q = S; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
