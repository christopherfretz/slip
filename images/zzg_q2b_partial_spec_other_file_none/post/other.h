#include "x.h"
namespace other { struct O { int v; }; }
namespace acme {
template <class T> struct P<T *> { int q; };
}
