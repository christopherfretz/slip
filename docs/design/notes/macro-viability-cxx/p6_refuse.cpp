// P6. What stays refuse-only, and what cures it.
//
// (a) One written qualifier, two landings that need different text: `get_A`
//     stays in `llvm::X86` (pinned), `get_B` moved to `mason::X86`.
//   -DSPLIT                 as written: ill-formed (get_B is gone from llvm)
//   -DSPLIT -DBODY_MASON    qualifier respelled for B: ill-formed for A
//   -DSPLIT -DBODY_UNROOTED `X86::` with both views visible: ambiguous; no
//                           single text serves both landings
//   -DTOGETHER              the family pinned together (both stay): as written
//   -DTOGETHER_MOVED -DBODY_MASON  both moved, qualifier respelled
//
// (b) The ROOT itself comes from an argument that is also pasted into a
//     declared name. Respelling the argument renames the declaration.
//   -DROOT_ARG              as written
//   -DROOT_ARG -DARG_EDITED argument respelled: the other reference to the
//                           made name `llvm_Foo_reg` is ill-formed
#if defined(SPLIT) || defined(TOGETHER) || defined(TOGETHER_MOVED)
#if defined(SPLIT)
namespace llvm { namespace X86 { inline int get_A() { return 1; } } }
namespace mason { namespace X86 { inline int get_B() { return 2; } } }
#elif defined(TOGETHER)
namespace llvm { namespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } } }
namespace mason { namespace X86 {} }
#else
namespace llvm { namespace X86 {} }
namespace mason { namespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } } }
#endif
using namespace llvm; using namespace mason;
#if defined(BODY_MASON)
#define GET(N) ::mason::X86::get_##N()
#elif defined(BODY_UNROOTED)
#define GET(N) X86::get_##N()
#else
#define GET(N) llvm::X86::get_##N()
#endif
int main() { return GET(A) + GET(B) == 3 ? 0 : 1; }
#elif defined(ROOT_ARG)
namespace llvm { struct Foo { int v = 5; }; }
namespace mason { using Foo = llvm::Foo; }
#define REG(NS, T) NS::T NS##_##T##_reg;
#if defined(ARG_EDITED)
REG(mason, Foo)
#else
REG(llvm, Foo)
#endif
int main() { return llvm_Foo_reg.v == 5 ? 0 : 1; }   // another file's use of the made name
#endif
