#pragma once
#include <m.h>
OPEN_PROJ
namespace {
inline int one() { return 1; }
}
inline int held() { return one(); }
CLOSE_PROJ
