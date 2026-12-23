#include "d.h"
namespace legacy { struct E { int v; }; }
int x = hit(legacy::E{});
int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
