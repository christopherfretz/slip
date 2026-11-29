#include <cstdio>
__attribute__((noinline)) int level(int) { return 2; }
int main() {
  if (level(1)) std::puts("taken: level(1) converts to true");
  else std::puts("not taken");
  bool b = level(1); std::printf("%d\n", (int)b);
}
