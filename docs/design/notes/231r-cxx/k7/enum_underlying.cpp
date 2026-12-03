#include "../head.h"
template <class T> struct W { enum E : decltype(sizeof(void_t<typename T::Nope> *)) { e }; };
int u = W<n::S>::e;
