#pragma once
#include "dep/dep.h"
namespace legacy {
struct Service {
  Status last;
  constexpr int run(int x) const { return ok(x).code + last.code; }
};
}
