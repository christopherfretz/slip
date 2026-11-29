#pragma once
#include "dep/dep.h"
namespace acme {
struct Service {
  legacy::Status last;
  constexpr int run(int x) const { return legacy::ok(x).code + last.code; }
};
}
