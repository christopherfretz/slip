#include "../head.h"
template <class T> struct W { void_t<typename T::Nope> *m() { return nullptr; } };
W<n::S> w;
