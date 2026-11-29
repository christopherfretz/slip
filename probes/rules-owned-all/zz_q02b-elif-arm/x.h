#pragma once
#if !DEP_WANTS_Y
namespace xns { int x_only(); }
#elif 1
#include "y.h"
#endif
