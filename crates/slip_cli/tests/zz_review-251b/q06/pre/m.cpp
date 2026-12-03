#include "d.h"
int *p = new int;
template <class T> T arg(void *(*)(decltype(sizeof 0), T));
using AV = decltype(arg(&::operator new));
namespace legacy { template <class T> int g(T) { return 1; } }
int u() { AV v{}; return g(v); }
