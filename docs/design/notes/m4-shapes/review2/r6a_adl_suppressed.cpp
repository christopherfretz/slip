// R6a as written: the callee legacy::f and the associated namespace legacy both stay, so the
// call is "kept". But the context moves into acme, where a dependency declares an object `f`
// (a customisation-point object). Ordinary lookup finds it and ADL is suppressed: silently
// another function.
namespace legacy { struct Dep {}; int f(Dep) { return 1; } }                    // dependency: stays
namespace acme { inline constexpr struct { int operator()(legacy::Dep) const { return 2; } } f{}; } // dependency
#ifdef POST
namespace acme { int g() { legacy::Dep d; return f(d); } }   // moved code, `f(d)` kept by R6a
#else
namespace legacy { int g() { Dep d; return f(d); } }
#endif
