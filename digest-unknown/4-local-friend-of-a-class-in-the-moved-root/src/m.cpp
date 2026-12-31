namespace legacy { struct X { int v = 3; }; inline int l() { struct L { friend struct X; int v = 3; }; return L().v; } }
int main() { return legacy::l(); }
