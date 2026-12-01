struct Pair { int p, q; };
#ifdef POST
extern "C" { namespace acme { auto [p, q] = Pair{1, 2}; } }
#else
extern "C" { namespace legacy { auto [p, q] = Pair{1, 2}; } }
#endif
