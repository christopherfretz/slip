namespace llvm { void die(const char * = "", const char * = "", int = 0); }
#if __has_builtin(__builtin_unreachable)
#define LLVM_BUILTIN_UNREACHABLE __builtin_unreachable()
#endif
#define LLVM_BUILTIN_TRAP __builtin_trap()
#ifndef NDEBUG
#define TRAP(msg) ::llvm::die(msg, __FILE__, __LINE__)
#elif !defined(LLVM_BUILTIN_UNREACHABLE)
#define TRAP(msg) ::llvm::die()
#elif LLVM_UNREACHABLE_OPTIMIZE
#define TRAP(msg) LLVM_BUILTIN_UNREACHABLE
#else
#define TRAP(msg) do { LLVM_BUILTIN_TRAP; LLVM_BUILTIN_UNREACHABLE; } while (false)
#endif
void f() { TRAP("stop"); }
namespace legacy { int move(); int stay(); }
