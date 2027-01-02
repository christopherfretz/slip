#pragma once
#include "info.h"
namespace legacy { namespace interp {
class Eval {
public:
#define GET_EVAL_PROTO
#include "ops.inc"
#undef GET_EVAL_PROTO
};
} }
