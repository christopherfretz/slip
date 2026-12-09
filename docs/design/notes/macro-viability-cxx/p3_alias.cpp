// P3. Can `namespace llvm = mason;` keep written and pasted `llvm::X`
// spellings valid?
//
//   -DALL_MOVED   nothing is left in `llvm`: the alias is legal and works
//   -DTWO_VIEW    a dependency still declares `namespace llvm` (the normal
//                 case of this migration): the alias is ill-formed
//   -DTWO_VIEW_ALIAS_FIRST  the alias is seen first: the dependency's
//                 `namespace llvm {` is ill-formed
namespace mason { namespace X86 { enum F { FEATURE_AVX = 4 }; } }
#if defined(TWO_VIEW)
namespace llvm { struct DependencyType {}; }      // a dependency that never migrates
namespace llvm = mason;
#elif defined(TWO_VIEW_ALIAS_FIRST)
namespace llvm = mason;
namespace llvm { struct DependencyType {}; }
#elif defined(ALL_MOVED)
namespace llvm = mason;
#endif
#define X86_FEATURE(ENUM) llvm::X86::FEATURE_##ENUM
int main() { return X86_FEATURE(AVX) == 4 ? 0 : 1; }
