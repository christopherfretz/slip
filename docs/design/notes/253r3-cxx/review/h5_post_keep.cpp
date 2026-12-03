namespace legacy { namespace { inline int uv = 1; } }
namespace acme { inline int g() { return uv; } }
int main() { return acme::g(); }
