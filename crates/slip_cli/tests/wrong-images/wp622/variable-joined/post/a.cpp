#include "dep/dep.h"
namespace acme { extern "C" { int v = 1; } inline void set(int x) { acme::v = x; } }
int main() { acme::set(1); int a = get(); acme::set(2); return a * 10 + get(); }
