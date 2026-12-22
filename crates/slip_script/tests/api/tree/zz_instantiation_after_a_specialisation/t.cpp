template <class T> void f(T) {}
template <> void f<int>(int) {}
template void f<int>(int);
template void f<char>(char);
template <class T> int v = 1;
template <> int v<int> = 2;
template int v<int>;
template int v<char>;
