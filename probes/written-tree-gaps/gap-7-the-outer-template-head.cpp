// The outer head of a member of a class template defined out of its class.
// Missing: which head each written parameter list belongs to; the outer
// head's parameters, their default arguments and constraints are reached from
// no declaration.
// Needed by: signature change.
template <class T, int A> struct X { template <class U> void m(U); void p(); };
template <class T, int A> template <class U> void X<T, A>::m(U) {}
template <class T, int A> void X<T, A>::p() {}
