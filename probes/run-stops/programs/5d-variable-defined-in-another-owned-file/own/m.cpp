namespace legacy { int g() { extern int v; return v; } }
int main() { return legacy::g(); }
