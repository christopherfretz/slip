namespace legacy { extern "C" int cf(int x) { return x; }
extern "C" { int g() { int cf(int); return cf(7); } } }
int main() { return legacy::g(); }
