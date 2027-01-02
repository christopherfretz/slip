namespace acme { static int k() { return 9; } static int v = 2; }
int g() { return acme::k() + acme::v; }
