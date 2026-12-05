#pragma once
#include "g.h"
namespace other { constexpr bool operator==(G, int) { return false; } }
namespace acme { using namespace other; }
