#pragma once
#include "info.h"
namespace legacy { namespace interp {
class Link {
public:
#define GET_LINK_PROTO
#include "ops.inc"
#undef GET_LINK_PROTO
};
} }
