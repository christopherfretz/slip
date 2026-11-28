// §6.4: the proof counts only *unqualified* identifier and operator tokens after the position.
// Qualified lookup into a namespace also searches the namespaces its using-directives nominate,
// so the inserted directive changes `::Foo` (and `M::Foo` for a directive inside M).
namespace legacy { struct Foo { int a; }; }                  // dependency, stays
namespace acme   { struct Foo { int b; }; struct Bar {}; }   // dependency, already in acme
using namespace legacy;
#ifdef POST
using namespace acme;          // inserted: no unqualified token after it is in acme's set ...
#endif
int h() { ::Foo f{1}; return f.a; }   // ... but `::Foo` is qualified, and is now ambiguous
