inline int n=0; int s[64]; inline int next(int i){ s[n]=i; return ++n; }
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next(T::id);
template<class T> struct Y{ static int m; }; template<class T> int Y<T>::m=next(20+T::id);
template<class T> inline int vt=next(40+T::id);
template<class T> auto af(){ return Y<T>::m; }
template<class T> int rd(){ return X<T>::m+vt<T>; }
template<class T> struct V{ virtual int f(){ return Y<V<T>>::m; } static constexpr int id=T::id+10; V(){} };
namespace legacy{ template<int N> struct E{ static constexpr int id=N; };
template<class T> int hit(T){ return rd<T>()+af<T>(); } inline int iv=next(60); static int sv=next(61);
template<class T> struct Reg{ static int r; }; template<class T> int Reg<T>::r=next(62); }
int aa_=next(63);
inline int y(){ return hit(legacy::E<1>{})+rd<legacy::E<2>>()+(new V<legacy::E<3>>)->id+legacy::Reg<legacy::E<4>>::r; }
int b=hit(legacy::E<5>{})+rd<legacy::E<6>>();
int main(){ y(); (void)(new V<legacy::E<7>>)->f(); int h=0; for(int i=0;i<n;++i) h=(h*31+s[i])%251; return h; }
