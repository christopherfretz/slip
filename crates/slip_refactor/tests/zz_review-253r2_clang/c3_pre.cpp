namespace x { inline int v = 3; }
namespace legacy { inline namespace v1 { using namespace ::x; } }
namespace legacy { inline int g() { return v; } }
int main() { return legacy::g(); }
