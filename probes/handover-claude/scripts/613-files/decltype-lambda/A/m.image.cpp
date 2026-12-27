#include "dep.h"
namespace mason { inline int k(int) { return 7; } }
using L = decltype([] { using namespace mason; return k('a'); });
int g() { return L{}(); }
int main() { return g(); }
