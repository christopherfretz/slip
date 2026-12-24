namespace legacy { int g() { extern int h(int); return 7; } }
int main() { return legacy::g(); }
