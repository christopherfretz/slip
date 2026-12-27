#include "ctor-redeclaration.h"
namespace legacy { struct E { int v; }; }
constexpr int x = sizeof(touch(legacy::E{}));
int probe() { n = 50; return 1; }
int main() { return n; }
