inline int n=0; int s[64]; inline int next(int i){ s[n]=i; return ++n; }
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next(T::id);
template<class T> struct Y{ static int m; }; template<class T> int Y<T>::m=next(20+T::id);
template<class T> inline int vt=next(40+T::id);
template<class T> auto af(){ return Y<T>::m; }
template<class T> int rd(){ return X<T>::m+vt<T>; }
template<class T> struct V{ virtual int f(){ return Y<V<T>>::m; } static constexpr int id=T::id+10; V(){} };
namespace a_much_longer_name_of_a_namespace{ template<int N> struct E{ static constexpr int id=N; };
template<class T> int hit(T){ return rd<T>()+af<T>(); } inline int iv=next(60); static int sv=next(61);
template<class T> struct Reg{ static int r; }; template<class T> int Reg<T>::r=next(62); }
int aa_=next(63);
inline int y(){ return hit(a_much_longer_name_of_a_namespace::E<1>{})+rd<a_much_longer_name_of_a_namespace::E<2>>()+(new V<a_much_longer_name_of_a_namespace::E<3>>)->id+a_much_longer_name_of_a_namespace::Reg<a_much_longer_name_of_a_namespace::E<4>>::r; }
int b=hit(a_much_longer_name_of_a_namespace::E<5>{})+rd<a_much_longer_name_of_a_namespace::E<6>>();
int main(){ y(); (void)(new V<a_much_longer_name_of_a_namespace::E<7>>)->f(); int h=0; for(int i=0;i<n;++i) h=(h*31+s[i])%251; return h; }
