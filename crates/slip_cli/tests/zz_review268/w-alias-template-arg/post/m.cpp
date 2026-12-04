namespace acme { struct S {}; using A = S; }
template <class T> int tf() { return 1; } int u() { return tf<acme::A>(); }
