#include "dep.h"
namespace acme { template <class T> struct Mine : legacy::B<T> { Mine() : legacy::B<T>(1) {} }; }
acme::Mine<int> m;
