#include "../head.h"
template <class T> struct W { enum E { e = sizeof(void_t<typename T::Nope> *) }; };
int u = W<n::S>::e;
