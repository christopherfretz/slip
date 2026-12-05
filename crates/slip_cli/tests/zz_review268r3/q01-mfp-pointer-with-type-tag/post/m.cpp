struct S;
namespace acme { int (S::*p)(void*, int) __attribute__((pointer_with_type_tag(mpi,1,2))); }
int u() { return acme::p != nullptr; }
