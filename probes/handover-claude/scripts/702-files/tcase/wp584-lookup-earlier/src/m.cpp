#include "dep/dep.h"
namespace legacy { struct A {}; }
namespace legacy { template <class T> int f(T) { return 4; } }
namespace legacy { inline int f(A) { return 9; } }
namespace legacy { template <class T> int call(T x) { return f(x); } }
int main() { return legacy::call(legacy::A{}); }
