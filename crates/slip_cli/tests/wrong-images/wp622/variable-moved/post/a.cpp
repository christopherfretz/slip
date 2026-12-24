#include "dep/dep.h"
namespace acme { extern "C" { int v = 1; } }
namespace acme2 { inline void set(int x) { acme::v = x; } }
int main() { acme2::set(1); int a = get(); acme2::set(2); return a * 10 + get(); }
