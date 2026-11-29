template<int N> struct Bq { static void g(); };
int f(int);
#ifdef B
long f(long);
#endif
namespace ns { template<class T> struct S { friend void Bq<sizeof(sizeof(f(T())))>::g(); }; }
ns::S<long> s;
