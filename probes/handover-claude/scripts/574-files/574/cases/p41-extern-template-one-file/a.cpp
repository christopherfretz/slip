#include "dep/dep.h"
#include "h1.h"
namespace legacy { int f() { return 0; } extern template struct Q<4>; }
// apart
// apart
namespace legacy { extern template struct Q<4>; }
int main() { return legacy::Q<4>().v(); }
