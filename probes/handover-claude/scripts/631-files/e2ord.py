H='''inline int n=0; inline int next(){return ++n;}
template<bool B,class T=int> struct eif{}; template<class T> struct eif<true,T>{ using type=T; };
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> struct I{ using type=int; };
struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}
'''
def cand(a,b=None): # a candidate that is dropped after its check read X<a>::m
    return 'namespace legacy{ } namespace acme{ template<class T> typename eif<(X<%s>::m,sizeof(T)>99),int>::type hit(T){return 1;} }\n'%a
def ctor(a): return 'template<class T> struct Q{ Q(const T&)=delete; };'
P={}
E='namespace legacy{ struct E{int v;}; }\nint x=hit(legacy::E{});\n'
# (i) first reference crosses the ordinary variable a
P['cross_dep']=(H+cand('T*'),E+'int a=next(); const int* u=&X<legacy::E*>::m; int c=next(); int main(){return a*16+c*4+X<legacy::E*>::m;}')
P['cross']=(H+cand('typename I<T>::type'),E+'int a=next(); const int* u=&X<int>::m; int c=next(); int main(){return a*16+c*4+X<int>::m;}')
# (ii) two instantiated variables swap
P['swap']=(H+cand('typename I<T>::type'),E+'const int* u1=&X<long>::m; const int* u=&X<int>::m; int main(){return X<long>::m*16+X<int>::m;}')
P['swap_dep']=(H+cand('T*'),E+'const int* u1=&X<long>::m; const int* u=&X<legacy::E*>::m; int main(){return X<long>::m*16+X<legacy::E*>::m;}')
# the same, asked in a static_assert between two others
S='namespace legacy{ struct E{int v;}; }\nint a=next(); static_assert(sizeof(int)==4); static_assert(sizeof(hit(legacy::E{}))==4); int b=next();'
P['sa_cross']=(H+cand('typename I<T>::type'),S+' const int* u=&X<int>::m; int c=next(); int main(){return a*64+b*16+c*4+X<int>::m;}')
# inside ONE ordinary class: the reference moves from r's initialiser to p's
P['grain']=(H+cand('typename I<T>::type'),'namespace legacy{ struct E{int v;}; }\nstruct Y{ static inline int p=next()+hit(legacy::E{}); static inline int q=next(); static inline int r=next()+0*X<int>::m; }; int main(){return Y::p*64+Y::q*16+Y::r*4+X<int>::m;}')
# control: same names, candidate that asks nothing
P['ctl']=(H+'namespace legacy{ } namespace acme{ template<class T> typename eif<(sizeof(T)>99),int>::type hit(T){return 1;} }\n',P['cross'][1])
