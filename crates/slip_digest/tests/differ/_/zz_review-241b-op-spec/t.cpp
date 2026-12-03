#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
struct FO;
template <class T> bool operator==(T, const FO &) { return true; }
struct FO { friend bool operator==<>(int (*)[sizeof(X)], const FO &); };
}
