#include "dep/dep.h"
extern "C" int c(int v) { return v; }
namespace legacy { template <class T> int g(T) { return c(); } }
int main() { return legacy::g(1); }
