namespace legacy { inline auto make = [] { struct M { int v = 4; }; return M(); }; }
// apart
// apart
namespace legacy { struct Kept { friend decltype(make()); int v = 3; }; }
int main() { return legacy::make().v + legacy::Kept().v; }
