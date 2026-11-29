int g(int);
void f(int x) { g(1); if (x) goto A; A:; B:; }
