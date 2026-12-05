namespace acme { extern "C" int a(); }
#pragma weak a
int u() { return acme::a(); }
