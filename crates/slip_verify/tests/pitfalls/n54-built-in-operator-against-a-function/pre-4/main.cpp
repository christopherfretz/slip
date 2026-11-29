#include "dep.h"

template <class T> struct CB { char a[sizeof(T() + T())]; };

namespace legacy {
enum E { e0 };
CB<E> cb;
}
