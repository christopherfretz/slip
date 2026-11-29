#include "dep.h"

template <class T> int fb() { char a[sizeof(T() + T())]; return sizeof(a); }

namespace legacy {
enum E { e0 };
int u = fb<E>();
}
