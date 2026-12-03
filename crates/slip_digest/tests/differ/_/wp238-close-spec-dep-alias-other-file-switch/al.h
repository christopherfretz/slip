#pragma once
#include "side.h"
namespace acme { template <class U> int g(U); }
namespace other { template <class U> int g(U); }
#ifdef B
namespace al = other;
#else
namespace al = acme;
#endif
