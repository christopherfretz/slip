namespace ext { struct E { int e; }; }
namespace acme { struct M { int m; }; namespace in { using namespace ::ext; } } namespace legacy { namespace in { struct S { ::ext::E x; }; } } namespace acme { struct N { int n; }; }
int main() { return legacy::in::S{{1}}.x.e; }
