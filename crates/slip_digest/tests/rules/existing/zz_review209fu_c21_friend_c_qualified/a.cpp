namespace acme { int x() { return 0; } }
namespace legacy { namespace d { struct S; extern "C" int cf(S*); struct S { friend int cf(S*); }; } int d::cf(d::S*) { return 1; } }
