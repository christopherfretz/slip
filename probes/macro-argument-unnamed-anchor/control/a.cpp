#include "a.h"
#define Check(C) do { if (!(C)) return false; } while (false)
template <class T> bool f(const std::vector<T> &V, T E) {
  if (!(llvm::is_contained(V, E))) return false;
  return llvm::is_contained(V, E);
}
bool use() { return f(std::vector<int>{1}, 1); }
