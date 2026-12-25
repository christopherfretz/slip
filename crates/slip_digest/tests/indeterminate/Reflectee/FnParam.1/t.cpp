// std: c++26
// §10.8 Reflectee `FnParam.1` (unsupported, §12): a reflection of this kind as a value.
// The unit is flagged by `Reflectee/FnParam` (`src/value.rs`).
#include "meta.h"
void g(int a);
constexpr auto r = std::meta::parameters_of(^^g)[0];
