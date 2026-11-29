#include "side.h"
// WP-207 adversarial variant (macro expansion): virtual methods and `final`
// produced from macros still populate the virtual-overrides list.
#define VIRT_METHOD(RET, NAME, PARAM) virtual RET NAME(PARAM) const
#define OVERRIDE_METHOD(RET, NAME, PARAM) RET NAME(PARAM) const
#define FINAL_SPEC final

struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
struct I { VIRT_METHOD(int, g, Base::X *) { return 1; } };
template <class T> struct VS : I { OVERRIDE_METHOD(int, g, typename T::X *) { return 2; } };
template <class T> struct VSF : I { VIRT_METHOD(int, g, typename T::X *) FINAL_SPEC { return 3; } };
VS<n::S> vs{};
VSF<n::S> vsf{};
