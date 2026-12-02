namespace acme {
extern "C" int w();
int m() { return 2; }
}
int u() { return acme::m(); }
