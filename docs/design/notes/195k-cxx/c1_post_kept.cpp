namespace legacy { extern "C" { inline int cf(int) { return 0; } } }
int cf(long) { return 2; }
namespace acme { int g() { return cf(1); } }        // row kept as written: silent change
int main() { return acme::g(); }
