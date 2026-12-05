namespace acme { enum class __attribute__((availability(android, unavailable))) E { A }; }
int u() { acme::E e{}; return (int)e; }
