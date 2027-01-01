// p45g: p39 run with -D_GLIBCXX_GTHREAD_USE_WEAK=0 (EXTRA_FLAGS): libstdc++ declares no weak references.
#include <memory>
namespace legacy::proj {
struct Item { int v = 1; };
}  // namespace legacy::proj
int main() { auto p = std::make_shared<legacy::proj::Item>(); return p->v == 1 ? 0 : 1; }
