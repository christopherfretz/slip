#include "../head.h"
template <class T> using RA = void_t<typename T::Nope> *;
RA<n::S> a;
RA<n::S> b;
