extern const int k;
template <class T> struct X { static inline int m = k; };
template struct X<int>;
extern const int k = 7;
template struct X<long>;
