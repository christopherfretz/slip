#include "d.h"
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
struct Later { };
int zz = sizeof(K<int>);
int main() { return full<Later>::value; }
