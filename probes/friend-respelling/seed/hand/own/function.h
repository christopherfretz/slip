#pragma once
#include "traits.h"
namespace acme {
class Function {
  friend class ListTraits<Function>;
  ::legacy::Module *parent = nullptr;

public:
  ::legacy::Module *getParent() { return parent; }
};
// Tied to nothing: it can move.
struct Loose {
  int n = 1;
};
} // namespace acme
