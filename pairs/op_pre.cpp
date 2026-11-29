namespace legacy { struct X { }; bool operator!=(X, X); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void a2() { legacy::X a, b; ASSERT(legacy::operator!=(a, b)); }
