char f(int);
namespace ns {
template <class T> struct P;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
}
#ifdef B
long f(long);
#endif
namespace ns { int k; template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { int x; }; }
