#pragma once
#include "dep/foo.h"
#include "mover.h"
namespace M {
using namespace legacy;
constexpr int use_mover() { return acme::mover(); }
}
