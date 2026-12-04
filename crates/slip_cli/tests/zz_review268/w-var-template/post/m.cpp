namespace acme { template <class T> T vt = T(1); }
int *p = &acme::vt<int>;
