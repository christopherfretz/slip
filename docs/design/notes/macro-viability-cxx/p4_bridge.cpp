// P4. A bridge that keeps the old spelling valid without editing the macro.
//
//   (none)          before the migration: dependency code in `llvm` calls ::h
//   -DDIRECTIVE     `namespace llvm { using namespace mason; }`: the pasted
//                   spelling compiles, and the DEPENDENCY's unqualified call
//                   silently changes its callee (exit 1)
//   -DDIRECTIVE -DNESTED_VIEW  `llvm::X86` still has a view of its own (a
//                   stayer): the directive on `llvm` no longer reaches
//                   `mason::X86`, the pasted spelling is ill-formed again
//   -DDECLARATION   `namespace llvm::X86 { using mason::X86::F; using enum
//                   mason::X86::F; }` (C++20): compiles, the dependency keeps
//                   its callee
int h(long) { return 1; }                               // found by the dependency today
namespace mason {
int h(int) { return 2; }                                // moved here from llvm's own code
namespace X86 { enum F { FEATURE_AVX = 4 }; }
}
#if defined(DIRECTIVE)
namespace llvm { using namespace mason; }
#ifdef NESTED_VIEW
namespace llvm { namespace X86 { struct Stayer {}; } }
#endif
#elif defined(DECLARATION)
namespace llvm { namespace X86 { using mason::X86::F; using enum mason::X86::F; } }
#else
namespace llvm { int h(int) { return 2; } namespace X86 { enum F { FEATURE_AVX = 4 }; } }
#endif
// A dependency that still lives in `llvm` and is not ours to edit.
#if defined(DIRECTIVE) || defined(DECLARATION)
namespace llvm { namespace dep { int call() { return ::h(0L) == 1 ? h(0) : 0; } } }
#else
namespace llvm { namespace dep { int call() { return 1; } } }   // before: stands for its own answer
#endif
#define X86_FEATURE(ENUM) llvm::X86::FEATURE_##ENUM
int main() {
  if (X86_FEATURE(AVX) != 4) return 3;
  // The dependency's `h(0)` inside namespace llvm: before the bridge it can only
  // find ::h(long) -> 1. With the directive it finds mason::h(int) -> 2.
  return llvm::dep::call() == 1 ? 0 : 1;
}
