int h() { return 3; }
struct L { friend int h(); int v = 3; };
namespace legacy { int g() { return 0; } }
int main() { return L().v; }
