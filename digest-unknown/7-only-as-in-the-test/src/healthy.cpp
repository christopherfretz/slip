namespace legacy { int f() { return 7; } }
int main() { return legacy::f() - 7; }
