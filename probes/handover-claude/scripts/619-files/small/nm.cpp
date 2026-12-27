template <class T> int j() { return [](int x) requires (sizeof(T) == 4) { return x; }(1); }
int k() { return j<int>(); }
