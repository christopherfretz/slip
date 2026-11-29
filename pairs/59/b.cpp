int g(int);
int f(int x) { g(1); switch (x) { case 1 ... 4: return 1; } return 0; }
