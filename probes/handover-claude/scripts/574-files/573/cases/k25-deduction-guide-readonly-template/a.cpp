#include "dep/dep.h"
namespace legacy { template <class T> DG(T (&)[DEPK()]) -> DG<T>; }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
