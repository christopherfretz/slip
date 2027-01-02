#pragma once
#include "info.h"
namespace legacy { namespace eval {
class Eval {
public:
#define GET_EVAL_PROTO
#include "ops.inc"
#undef GET_EVAL_PROTO
};
} }
