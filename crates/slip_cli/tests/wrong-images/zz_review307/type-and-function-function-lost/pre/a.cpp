namespace legacy { struct N { int k = 6; }; inline int N(int) { return 7; } }
namespace client { using legacy::N; inline int g() { struct N n; return n.k; } }
int main() { return client::g() + legacy::N(1); }
