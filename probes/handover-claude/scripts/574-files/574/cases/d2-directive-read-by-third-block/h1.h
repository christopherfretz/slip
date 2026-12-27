#pragma once
#include "dep/dep.h"
namespace legacy { namespace n1 { inline int k(long) { return 1; } } inline int k(...) { return 2; } }
