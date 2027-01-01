// p39: a class of legacy::proj and <memory>'s std::shared_ptr (libstdc++'s thread hooks, gthr-default.h).
#include <memory>
namespace legacy::proj {
struct Item { int v = 1; };
}  // namespace legacy::proj
int main() { auto p = std::make_shared<legacy::proj::Item>(); return p->v == 1 ? 0 : 1; }
