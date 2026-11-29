namespace acme { struct X { }; bool operator!=(X, X); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void a2() { acme::X a, b; ASSERT(acme::operator!=(a, b)); }
