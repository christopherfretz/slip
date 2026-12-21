#include <vector>
namespace llvm {
template <class R, class E> bool is_contained(const R &Range, const E &Element) {
  for (auto &X : Range) if (X == Element) return true;
  return false;
}
} // namespace llvm
