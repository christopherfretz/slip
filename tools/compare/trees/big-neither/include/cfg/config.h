#pragma once
#include <vector>
#include "dep/base.h"
namespace legacy {
struct Setting { std::string key; int value = 0; Unit unit{}; };
using Settings = std::vector<Setting>;
int checksum(const Settings &s);
int footprint();
}  // namespace legacy
