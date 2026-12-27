// std: c++26
// §10.8 Reflectee `Object.0` (unsupported, §12): a reflection of this kind as a value.
// The unit is flagged by `Reflectee/Object` (`src/value.rs`).
#include "meta.h"
int o;
constexpr auto r = std::meta::reflect_object(o);
