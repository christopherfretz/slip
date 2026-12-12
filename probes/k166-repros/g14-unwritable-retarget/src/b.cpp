namespace legacy {
inline int g() { return 1; }
}
using namespace legacy;
int w() { return g(); }
