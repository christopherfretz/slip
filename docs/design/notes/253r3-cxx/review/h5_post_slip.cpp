namespace legacy { namespace { inline int uv = 1; } }
namespace acme { inline int g() { return legacy::uv; } }
int main() { return acme::g(); }
