int g(int);
int f() { g(1); static int s = 2; return s; }
