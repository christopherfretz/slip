#include "side.h"
// WP-231 (Kiln WP-3920 companion): a generic lambda's abbreviated constrained
// parameter `C<typename T::X> auto p` emits a per-specialisation `SpecRef` row
// at Kiln `fba458ceb`, so renaming `n::S::X` to `h` (making `T::X` find
// `Base::X`) is caught determinately on `fl<n::S>()::<operands>`.
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fl() { auto g = [](C<typename T::X> auto p) -> int { return p; }; return g(0); }
int u = fl<n::S>();
