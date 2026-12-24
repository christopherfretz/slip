namespace legacy { int g() { int h(int); return h(7); } }
int main() { return legacy::g(); }
