template <class T, int N = 2> struct S { T m; template <class U> class In {}; };
template <class T> requires (sizeof(T) > 1) union U;
