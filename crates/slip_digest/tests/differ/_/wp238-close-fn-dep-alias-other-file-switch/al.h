#pragma once
#include "side.h"
namespace acme { int h(long); int h(double); }
namespace other { int h(long); int h(double); }
#ifdef B
namespace al = other;
#else
namespace al = acme;
#endif
