#include "d.h"
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
struct Later { };
int zz = sizeof(K<int>) > 0;
int main() { return sizeof(au<Later>()) == 4 ? 7 : 50; }
