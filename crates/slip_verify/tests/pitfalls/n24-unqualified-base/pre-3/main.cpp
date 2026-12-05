#include "dep.h"

namespace legacy {
template <class T> struct Mine : B<T> { Mine() : B<T>(1) {} };
}
