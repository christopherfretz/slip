#include "new_dep.h"
namespace legacy { int g(int); }
using namespace legacy;
using namespace acme;
int u() { return g(1); }
template <class T> struct H { H(T); template <class U> explicit(sizeof(U) == 0) H(U *); };
H z = 1;
