int f(int);
#ifdef B
long f(long);
#endif
namespace ns {
template<int N> struct Bq { static void g(); };
template<int N> void Bq<N>::g() { }
template void Bq<sizeof(f(1L))>::g();
}
