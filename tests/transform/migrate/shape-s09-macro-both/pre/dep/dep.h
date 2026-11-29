#pragma once
#include "qual.h"
namespace legacy {
constexpr int dep = 1;
}
constexpr int ro_user() { return QUAL(dep); }
