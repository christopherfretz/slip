namespace legacy { struct N { int k = 6; }; inline int N(int) { return 7; } }
namespace client { using legacy::N; inline int g() { return N(1); } }
int main() { return client::g(); }
