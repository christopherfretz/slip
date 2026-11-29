#pragma once
#include "dep/dep.h"
namespace legacy {
constexpr int mine = 2;
}
using namespace legacy;
constexpr int sum() { return dep + mine; }
