constexpr int f(int n){ return 5+(n<<1); }
template<class T> struct X{ static const int m=f(-int(sizeof(T)/4)); };
int main(){ return 30+int(X<int>::m); }
