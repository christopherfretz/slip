namespace legacy { int f(struct N *n) { return n ? 1 : 7; } }
int main() { return legacy::f(nullptr); }
