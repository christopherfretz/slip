namespace acme { template <class T> concept Small = sizeof(T) <= 4; }
int g() { return acme::Small<char> ? 9 : 0; }
