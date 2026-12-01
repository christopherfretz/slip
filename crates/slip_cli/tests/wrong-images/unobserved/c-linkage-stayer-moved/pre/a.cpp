namespace legacy {
extern "C" int w();
int m() { return 2; }
}
int u() { return legacy::m(); }
