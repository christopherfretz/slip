#include "side.h"
#ifdef B
#define NS acme
#else
#define NS legacy
#endif
#include "new_dep.h"
#include "own_dir.h"
#include "ro_inc.h"
#ifdef B
template <class T> T f(T t) { return acme::forward<T>(t); }
#else
template <class T> T f(T t) { return legacy::forward<T>(t); }
#endif
