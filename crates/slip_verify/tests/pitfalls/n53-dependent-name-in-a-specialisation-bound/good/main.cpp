#include "dep.h"

template <class T> unsigned make(T);
template <class T> struct CB { char a[sizeof(make((T *)0))]; };

namespace acme {
using legacy::make;
struct Y {};
CB<Y> cb;
}
