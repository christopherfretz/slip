#pragma once
#if !DEP_WANTS_Y
namespace xns { int x_only(); }
#else
#include "y.h"
#endif
