#include "x.h"
namespace other { struct O { int v; }; }
template <class T> struct acme::P<T *> { int q; };
