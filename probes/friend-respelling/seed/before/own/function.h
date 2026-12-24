#pragma once
#include "traits.h"
namespace legacy {
class Function {
  friend class ListTraits<Function>;
  Module *parent = nullptr;

public:
  Module *getParent() { return parent; }
};
// Tied to nothing: it can move.
struct Loose {
  int n = 1;
};
} // namespace legacy
