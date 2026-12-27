#include "dep/dep.h"
#include "h1.h"
namespace legacy { template <class T> int e(T); extern template int e(int); int g() { return e(0); } }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
