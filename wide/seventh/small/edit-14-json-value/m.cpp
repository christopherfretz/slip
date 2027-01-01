// As ClangScanDeps.cpp (hand edit 14): both classes are of the new namespace, and one is found by the moved directive only.
#include "dep.h"
#include "res.h"
using namespace legacy;
int f(Here h) {
  using namespace neu::json;
  return Value(h.h).b;
}
int main() { return f(Here()); }
