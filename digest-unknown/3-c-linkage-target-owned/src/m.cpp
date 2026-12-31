namespace acme { extern "C" int cf(int); }
namespace legacy { extern "C" int cf(int x) { return x; } }
int main() { return legacy::cf(4); }
