namespace ext { struct E { int e; }; }
namespace acme { namespace in { using namespace ::ext; } struct M { int m; }; }
namespace legacy { namespace in { struct S { ::ext::E x; }; } }
int use() { return legacy::in::S{{1}}.x.e + acme::M{2}.m; }
