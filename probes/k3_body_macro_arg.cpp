char f(int);
#ifdef B
long f(long);
#endif
namespace ns {
#define WRAP(name, body) template <class T> int name(T t) body
#define CALL(x) sizeof(f(x))
WRAP(g1, { return sizeof(f(t)); })
WRAP(g2, { return CALL(t); })
int use() { return g1(1L) + g2(1L); }
}
