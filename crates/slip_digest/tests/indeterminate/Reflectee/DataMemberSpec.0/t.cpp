// std: c++26
// §10.8 Reflectee `DataMemberSpec.0` (unsupported, §12): a reflection of this kind as a value.
// The unit is flagged by `Reflectee/DataMemberSpec` (`src/value.rs`).
#include "meta.h"
constexpr auto r = std::meta::data_member_spec(^^int, {.name = "x"});
