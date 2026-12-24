#include "d.h"
namespace legacy { struct E { int v; }; }
constexpr int x = sizeof(h<legacy::E>(0));
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
