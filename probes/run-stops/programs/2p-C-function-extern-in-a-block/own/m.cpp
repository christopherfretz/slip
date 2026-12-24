namespace legacy { int g() { extern int cf(int); return cf(7); } int cf(int x) { return x; } }
int main() { return legacy::g(); }
