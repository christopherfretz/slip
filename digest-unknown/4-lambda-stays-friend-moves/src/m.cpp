namespace legacy { int h2() { return 3; } }
// apart
// apart
namespace legacy { inline auto holder_kept = [] { int h2(); struct L { friend int h2(); int v = 4; }; return L().v + h2(); }; }
int main() { return legacy::holder_kept(); }
