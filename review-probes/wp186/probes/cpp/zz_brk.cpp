int g(int x) { int r = 0; do { ({ if (x) break; 0; }); r = 1; } while (false); return r; }
int h(int n, bool c) { int r = 0; switch (n) { case 0: r = c ? ({ case 1: 5; }) : 6; } return r; }
int main() { return g(1); }
