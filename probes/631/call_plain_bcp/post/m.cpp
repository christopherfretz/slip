#include "d.h"
namespace acme { struct E { int v; }; }
int x = hit(acme::E{});
int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
