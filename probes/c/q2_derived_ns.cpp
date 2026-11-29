char f(int);
namespace ns {
template<class T> struct O { template<class U> static auto g(U u) -> decltype(f(u)); };
template<> template<class U> auto O<char>::g(U u) -> decltype(f(u));
}
#ifdef B
long f(long);
#endif
namespace ns {
template<> template<class U> auto O<char>::g(U u) -> decltype(f(u)) { return f(u); }
int use() { return (int)O<char>::g(1); }
}
