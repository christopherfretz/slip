#include "dep.h"

template <class T> struct CB { char a[sizeof(T() + T())]; };

namespace acme {
using legacy::operator+;
enum E { e0 };
CB<E> cb;
}
