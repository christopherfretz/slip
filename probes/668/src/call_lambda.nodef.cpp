template<class T> struct X{ static const int m=[]{ return int(sizeof(T)); }(); };
int main(){ return 30+int(X<int>::m); }
