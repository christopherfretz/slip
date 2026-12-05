#include "../head.h"
template <class T> struct W { operator void_t<typename T::Nope> *() { return nullptr; } };
W<n::S> w;
