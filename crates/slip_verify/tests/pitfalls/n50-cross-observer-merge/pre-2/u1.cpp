namespace legacy { int g(int x) { return x; } int helper() { return 1; } }
int a = legacy::g(1) + legacy::helper();
