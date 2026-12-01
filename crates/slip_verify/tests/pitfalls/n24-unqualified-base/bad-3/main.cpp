#include "dep.h"

namespace acme {
template <class T> struct Mine : legacy::B<T> { Mine() : B<T>(1) {} };
}
