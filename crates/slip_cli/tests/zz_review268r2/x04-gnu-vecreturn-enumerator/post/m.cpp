namespace acme { enum E { e __attribute__((vecreturn)) }; int a() { return e; } }
int u() { return acme::a(); }
