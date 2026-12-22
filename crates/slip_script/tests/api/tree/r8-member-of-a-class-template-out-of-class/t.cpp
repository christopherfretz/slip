template <class T> struct X { void p(); struct Q; static int s; };
template <class T> void X<T>::p() {}
template <class T> struct X<T>::Q { int k; };
template <class T> int X<T>::s = 1;
