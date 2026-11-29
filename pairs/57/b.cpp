int g(int);
int f() { g(1); if !consteval { return 1; } else { return 2; } }
