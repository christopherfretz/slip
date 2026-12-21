#include "a.h"
#define Check(C) do { if (!(C)) return false; } while (false)
template <class T> bool f(const std::vector<T> &V, T E) {
  Check(llvm::is_contained(V, E));
  return llvm::is_contained(V, E);
}
bool use() { return f(std::vector<int>{1}, 1); }
