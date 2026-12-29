const char *volatile last;
#ifdef WRONG
using P = void;
#else
using P = int;
#endif
#ifndef __clang__
#define W(T, S) static inline const char *which(T) { const char *r; asm("#NO_APP\n.pushsection .rodata\n_ZTS" S ":\n\t.string \"" S "\"\n\t.popsection\n\tadrp %0, _ZTS" S "\n\tadd %0, %0, :lo12:_ZTS" S : "=r"(r)); return r; }
#else
#define W(T, S) static inline const char *which(T) { return S; }
#endif
W(int *, "1a") W(void *, "1b")
namespace legacy { int run() { P *p = nullptr;
  last = which(p); return last[1] == 'a' ? 7 : 50; } }
int main() { return legacy::run(); }
