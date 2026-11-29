#include <cstdio>
enum EB : bool { F, T };
enum class EBs : bool { F, T };
#ifdef CE
static_assert(static_cast<EB>(2) == T, "ce: EB(2)==T");
static_assert(static_cast<int>(static_cast<EB>(2)) == 1, "ce: (int)EB(2)==1");
static_assert(static_cast<EBs>(2) == EBs::T, "ce: EBs(2)==T");
#endif
int g2 = 2;
__attribute__((noinline)) EB mk(int x) { return static_cast<EB>(x); }
int main() {
  printf("const fold: %d %d %d\n", static_cast<EB>(2) == T, (int)static_cast<EB>(2), static_cast<EBs>(2) == EBs::T);
  printf("runtime: %d %d\n", mk(g2) == T, (int)mk(g2));
  constexpr EB c = static_cast<EB>(2);
  printf("constexpr var: %d\n", (int)c);
}
