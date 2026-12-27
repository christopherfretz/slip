// std: c++26
// §10.8 Reflectee `Null` (unsupported, §12): a reflection of this kind as a value.
// The unit is flagged by `Reflectee/Null` (`src/value.rs`).
#include "meta.h"
template <std::meta::info V> struct A;
A<std::meta::info{}> *r;
