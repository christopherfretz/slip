int l() { struct L { int v = 3; }; return L().v; }
namespace legacy { int g() { return 0; } }
int main() { return l(); }
