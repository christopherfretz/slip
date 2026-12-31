namespace legacy { int h1() { return 3; } }
// apart
// apart
namespace legacy { inline auto friend_kept = [] { int h1(); struct L { friend int h1(); int v = 4; }; return L().v + h1(); }; }
int main() { return legacy::friend_kept(); }
