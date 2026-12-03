#include "../head.h"
template <class T, void_t<typename T::X> *P = nullptr> struct DN {};
DN<n::S, nullptr> x;
