// owned header: a using-directive at namespace scope names the read-only legacy::vend relatively
#pragma once
#include "vend.h"
namespace legacy::proj::unit {
using namespace vend;
inline int h() { return real_id; }
}  // namespace legacy::proj::unit
