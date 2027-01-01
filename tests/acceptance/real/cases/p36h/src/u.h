// owned header: a namespace alias at namespace scope names the read-only legacy::vend relatively
#pragma once
#include "vend.h"
namespace legacy::proj::unit {
namespace V = vend;
inline int h() { return V::real_id; }
}  // namespace legacy::proj::unit
