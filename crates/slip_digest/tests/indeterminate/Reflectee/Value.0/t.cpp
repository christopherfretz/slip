// std: c++26
// §10.8 Reflectee `Value.0` (unsupported, §12): a reflection of this kind as a value.
// The unit is flagged by `Reflectee/Value` (`src/value.rs`).
#include "meta.h"
constexpr auto r = std::meta::reflect_constant(1);
