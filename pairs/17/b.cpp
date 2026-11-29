int g(int);
int f(int a = [] { return 2; }()) { g(1); return a; }
