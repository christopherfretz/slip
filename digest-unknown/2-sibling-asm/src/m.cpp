namespace legacy { asm(""); int f() { return 4; } }
int main() { return static_cast<int>(legacy::f()); }
