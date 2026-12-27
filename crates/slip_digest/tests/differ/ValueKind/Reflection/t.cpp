// std: c++26
#include "side.h"
// §8 ValueKind `Reflection`: a reflection against a number (the type differs too).
template <auto V> struct H;
#ifdef B
H<1>* x;
#else
H<^^int>* x;
#endif
