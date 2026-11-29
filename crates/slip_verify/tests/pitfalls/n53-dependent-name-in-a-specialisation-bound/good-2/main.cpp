#include "dep.h"

template <class T> unsigned make(T);
template <class T> int fb() { char b[sizeof(make((T *)0))]; return sizeof(b); }

namespace acme {
using legacy::make;
struct Y {};
int u = fb<Y>();
}
