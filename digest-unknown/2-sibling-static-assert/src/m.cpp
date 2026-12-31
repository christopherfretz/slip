namespace legacy { static_assert(true); int f() { return 4; } }
int main() { return static_cast<int>(legacy::f()); }
