#include "dep/dep.h"
namespace legacy { template <class T> struct G { G(T *) {} }; template <class T> G(T (&)[DEPK()]) -> G<T>; }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
