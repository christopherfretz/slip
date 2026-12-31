namespace legacy { int h() { return 3; } }
// apart
// apart
namespace legacy { inline auto l = [] { return 4; }; }
int main() { return legacy::l(); }
