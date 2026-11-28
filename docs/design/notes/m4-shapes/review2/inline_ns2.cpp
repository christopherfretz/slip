// Versioned inline namespace in the destination (libc++ style): acme has `inline namespace __1`
// from a dependency, declaring `S`. Moved code that names an unqualified `S` meaning ::S finds
// acme::__1::S after the move. R5 covers this only if the destination set includes the
// identifiers of D's inline namespaces, as amended.
struct S { static constexpr int v = 1; };                         // global
namespace acme { inline namespace __1 { struct S { static constexpr int v = 2; }; } }   // dependency
#ifdef POST
namespace acme { static_assert(S::v == 1); }
#else
namespace legacy { static_assert(S::v == 1); }
#endif
