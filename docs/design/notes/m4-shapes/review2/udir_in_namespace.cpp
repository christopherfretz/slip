// A directive inside namespace M: its scope is the namespace, so a *later block* of M, in another
// header the TU includes after, finds through it; and so does a qualified M::Foo anywhere after.
namespace legacy { struct Foo { int a; }; }     // dependency, stays
namespace acme   { struct Foo { int b; }; }     // dependency
namespace M { using namespace legacy; }
#ifdef POST
namespace M { using namespace acme; }           // inserted; S = this block, nothing after it in S
#endif
namespace M { int h() { Foo f{1}; return f.a; } }   // a later block of M (another file)
int k() { M::Foo f{1}; return f.a; }                 // qualified, outside M (a dependency, say)
