#include "dep/dep.h"
namespace legacy { namespace d { template <class T> struct S { int v = 1; }; } }
template <> struct d::S<int> { int v = 7; };
int main() { return d::S<int>{}.v; }
