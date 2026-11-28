// U2: `using legacy::f;` names f(A) (dependency, stays) and f(B) (owned, moves). U2 splits it into
// `using legacy::f; using acme::f;`. acme already declares f (a dependency template): the new
// using-declaration brings it in, and a later call in that scope changes callee. No plan check.
namespace legacy { struct A {}; constexpr int f(A) { return 1; } }             // dependency
namespace acme { template <class T> constexpr int f(T) { return 3; } }         // dependency
struct C { constexpr operator legacy::A() const { return {}; } };
#ifdef POST
namespace acme { struct B {}; constexpr int f(B) { return 2; } }
namespace user { using legacy::f; using acme::f; constexpr int g() { return f(C{}); } }
#else
namespace legacy { struct B {}; constexpr int f(B) { return 2; } }
namespace user { using legacy::f; constexpr int g() { return f(C{}); } }
#endif
static_assert(user::g() == EXPECT);   // pre 1 (f(A) via conversion), post 3 (the template, exact)
int main() {}
