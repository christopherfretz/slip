#include "dep/dep.h"
#include "h1.h"
namespace legacy { template <class T> int e(T) { return DEPK(); } template int e(int); }
int main() { return legacy::g(); }
