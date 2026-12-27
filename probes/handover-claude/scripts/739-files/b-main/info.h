#pragma once
#include <optional>
#include <tuple>
#include "dep/d.h"
#include "kind.h"
#include "frag.h"
namespace legacy {
class Keep {
public:
  int k = 2;
};
inline bool operator==(const Frag &a, const Frag &b) { return a.a == b.a; }
}
