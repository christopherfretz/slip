#pragma once
#include "dep/bm.h"
namespace legacy { namespace sys { namespace fs {
enum perms { r = 1, w = 2 };
inline perms operator|(perms a, perms b) { return perms(unsigned(a) | unsigned(b)); }
} } }
