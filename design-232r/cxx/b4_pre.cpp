namespace ext { struct E { int e; }; }
namespace legacy { struct M { int m; }; namespace in { using namespace ::ext; struct S { E x; }; } struct N { int n; }; }
int main() { return legacy::in::S{{1}}.x.e; }
