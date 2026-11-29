template<int N> struct Bq { static void g(); };
int f(int);
#ifdef B
long f(long);
#endif
namespace ns { struct L { friend void Bq<sizeof(f(1L))>::g(); }; }
