struct R { int* begin(); int* end(); }; R mk(); int c(); struct X {}; void ex();
int s(int i, R r) {
  ;
  { i++; }
  if (i) i++; else i--;
  if (int k = c(); k > 1) { } else if (c()) ;
  if (int k = c()) i = k;
  if constexpr (sizeof(int) == 4) { }
  while (i) { continue; } while (int w = c()) break;
  do i--; while (i);
  for (int j = 0, l = 1; j < l; ++j) c(); for (;;) break; for (i = 0; i < 2; i++) {}
  for (int x : r) c();  
  for (int z = 1; int y : mk()) { }
  switch (int q = c(); q) { case 1: c(); case 2: case 3: { c(); break; } case 4 ... 5: break; default: c(); }
  lab: c(); goto lab;
  try { ex(); throw X(); } catch (X& e) { c(); } catch (...) { }
  int a = 1, *b = &a, d; static int st; struct Loc { int z; } loc; using T = int; typedef int U; static_assert(true, "m"); extern int ee;
  [[likely]] if (i) {} [[maybe_unused]] int mu = 0;
  asm("nop" : "=r"(i) : "r"(a));
  return i;
}
int tryfn() try { return 1; } catch (int) { return 2; }
struct PP { int x, y; }; PP pr(); PP arrp[2]; void sb() { auto [a, b] = pr(); for (auto& [c, d] : arrp) c = d; }
