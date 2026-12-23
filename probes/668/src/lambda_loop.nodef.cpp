template<class T> struct X{ static const int m=[]{ int r=0; for(int i=0;i<int(sizeof(T))/4*300000;++i) ++r; return r?3:4; }(); };
int main(){ return 30+int(X<int>::m); }
