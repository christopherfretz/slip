#include <variant>
namespace llvm {
inline int g() { return 1; }
}
struct Vis {
  int operator()(int) const { return 0; }
};
int use() {
  std::variant<int> v;
  return std::visit(Vis{}, v) + llvm::g();
}
