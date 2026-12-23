#include "bm.h"
namespace mason { template <class A, class B, class = std::enable_if_t<std::is_enum_v<A> && std::is_enum_v<B>>> constexpr int operator|(A, B) { return 50; } }
#include "vi.h"
int main() { return llvm::ValueInfo().f(); }
