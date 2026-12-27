namespace acme { template <class T> requires (sizeof(T) > 2) int v(T) { return 7; } }
int g() { return acme::v(1); }
