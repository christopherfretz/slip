namespace acme { struct S {}; }
void g() { throw (acme::S *)0; }
