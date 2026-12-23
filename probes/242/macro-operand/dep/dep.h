#pragma once
#if DEP_USES_OWN
#define DEP_OWN_HEADER "own/own.h"
#include DEP_OWN_HEADER
#endif
namespace dep { int call(); }
