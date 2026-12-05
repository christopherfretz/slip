namespace ext { struct E { int e; }; }
namespace legacy { namespace in { using namespace ::ext; struct S { E x; }; } struct M { int m; }; }
int use() { return legacy::in::S{{1}}.x.e + legacy::M{2}.m; }
