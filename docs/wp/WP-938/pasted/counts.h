#pragma once
#include "dep/lib.h"
namespace app { namespace d {
enum { N_X_COUNT = 3 };
enum Other { N_Y_COUNT = 5 };
} }
#define COUNT_OF(NAME) app::d::N_##NAME##_COUNT
namespace app { inline int other() { return 0; } }
