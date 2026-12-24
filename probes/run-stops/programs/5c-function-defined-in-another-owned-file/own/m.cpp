namespace legacy { int g() { extern int h(int); return h(7); } }
int main() { return legacy::g(); }
