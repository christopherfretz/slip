// pre: namespace legacy { namespace x { inline int y() { return 1; } } namespace L = x; }  all M;  use: legacy::L::y()
namespace acme { namespace x { inline int y() { return 1; } } namespace L = x; }
#ifdef KEEP
int main() { return legacy::L::y() == 1 ? 0 : 1; }
#else
int main() { return acme::L::y() == 1 ? 0 : 1; }
#endif
