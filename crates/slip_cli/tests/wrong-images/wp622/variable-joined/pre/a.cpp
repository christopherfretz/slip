#include "dep/dep.h"
namespace legacy { extern "C" { int v = 1; } inline void set(int x) { legacy::v = x; } }
int main() { legacy::set(1); int a = get(); legacy::set(2); return a * 10 + get(); }
