int g(int);
int f() { g(1); try { g(2); } catch (int) { return 1; } return 0; }
