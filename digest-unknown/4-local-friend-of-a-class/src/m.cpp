struct X { int v = 3; };
int l() { struct L { friend struct ::X; }; return X().v; }
namespace legacy { int g() { return 0; } }
int main() { return l(); }
