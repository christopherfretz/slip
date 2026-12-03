#include "../head.h"
template <class T, void_t<typename T::Nope> *P = nullptr> struct DN {};
DN<n::S> x;
