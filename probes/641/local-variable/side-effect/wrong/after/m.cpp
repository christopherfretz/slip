#include "inj.h"
namespace mason { template <class T, class = std::enable_if_t<Inj<T>::v == 2>> int cand(T) { return 1; } }
#include "q.h"
int main() { return llvm::use(); }
