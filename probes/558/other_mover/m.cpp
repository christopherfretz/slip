namespace ext { enum F { a = 4 }; }
namespace legacy { using ext::a; }
int f() { using namespace legacy; return a; }
namespace legacy { int other() { return 0; } }
int main() { return f(); }
