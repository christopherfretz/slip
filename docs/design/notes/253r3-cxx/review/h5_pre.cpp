namespace legacy { namespace { inline int uv = 1; } }
namespace legacy { inline int g() { return uv; } }
int main() { return legacy::g(); }
