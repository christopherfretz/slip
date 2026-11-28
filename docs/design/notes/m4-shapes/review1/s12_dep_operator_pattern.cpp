// R6b(iii) relies on digest equality, but a template PATTERN's digest holds the definition-context
// operator set (digest-kinds `oper_lookups`). A moved template's dependent `a == b`: pre-image the
// unqualified lookup at the definition walks legacy then :: ; post-image acme declares an unrelated
// operator== (any real destination does), which hides the global one.
// (a) Usually harmless (ADL finds the operand's operator at instantiation) but the pattern digest
//     differs: a verify finding for every moved template with a dependent operator.
// (b) Here it changes the program: the operand's operator== is declared at global scope, not in N.
namespace N { struct P { int v; }; }
constexpr bool operator==(N::P a, N::P b) { return a.v == b.v; }        // global, stays
namespace acme { struct Q {}; constexpr bool operator==(Q, Q) { return true; } }   // dependency
#ifdef POST
namespace acme { template <class T> constexpr bool same(T a, T b) { return a == b; } }
static_assert(acme::same(N::P{1}, N::P{1}));
#else
namespace legacy { template <class T> constexpr bool same(T a, T b) { return a == b; } }
static_assert(legacy::same(N::P{1}, N::P{1}));
#endif
int main() {}
