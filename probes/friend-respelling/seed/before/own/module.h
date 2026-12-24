#pragma once
#include "function.h"
#include "rng.h"
namespace legacy {
class Module {
  friend class ListTraits<Function>;
  int functions = 0;

public:
  int size() { return functions; }
  int roll() { return Rng(4).next(); }
};
} // namespace legacy
