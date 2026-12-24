int f();
template <class T> struct Reg { static int r; };
template <class T> int Reg<T>::r = f();
namespace {
struct Y {};
}
int u() { return Reg<Y>::r; }
