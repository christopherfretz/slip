int g(int);
int f(int a = [] { return 1; }()) { g(1); return a; }
