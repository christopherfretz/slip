namespace legacy { int g() { extern int v; return 7; } }
int main() { return legacy::g(); }
