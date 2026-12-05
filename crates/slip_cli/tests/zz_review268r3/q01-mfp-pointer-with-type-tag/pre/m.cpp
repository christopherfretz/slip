struct S;
namespace legacy { int (S::*p)(void*, int); }
int u() { return legacy::p != nullptr; }
