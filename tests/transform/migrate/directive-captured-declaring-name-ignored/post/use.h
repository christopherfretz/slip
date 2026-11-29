#pragma once
#include "dep/dep.h"
namespace acme {
constexpr int mine = 2;
}
using namespace legacy;
using namespace acme;
constexpr int sum() { return dep + mine; }
