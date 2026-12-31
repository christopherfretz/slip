namespace legacy { inline auto closure_kept = [] { return 4; }; }
// apart
// apart
namespace legacy { struct C { friend decltype(closure_kept); int v = 3; }; }
int main() { return legacy::closure_kept() + legacy::C().v; }
