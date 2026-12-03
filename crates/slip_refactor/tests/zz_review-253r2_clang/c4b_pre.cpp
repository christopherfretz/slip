namespace x { inline int v = 4; }
namespace legacy { namespace A2 { using namespace ::x; } }
namespace legacy { inline int g() { using namespace ::legacy::A2; return v; } }
int main() { return legacy::g(); }
