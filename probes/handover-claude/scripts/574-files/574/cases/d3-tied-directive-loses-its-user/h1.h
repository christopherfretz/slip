#pragma once
#include "dep/dep.h"
namespace ext { inline int k(long) { return 1; } } inline int k(...) { return 2; }
