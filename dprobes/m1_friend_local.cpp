template<int N> struct Bq { static void g(); };
int f(int);
#ifdef B
long f(long);
#endif
template<class T> void g() { struct L { friend void Bq<sizeof(sizeof(f(T())))>::g(); }; }
void use() { g<int>(); }
