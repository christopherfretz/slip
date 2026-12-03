namespace x { namespace { int v = 1; } }
namespace legacy { using namespace x; }               // dependency: stays
namespace legacy { inline int g() { return v; } }     // owned: moves
int main() { return legacy::g(); }
