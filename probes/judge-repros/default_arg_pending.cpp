// A function template whose parameter has a default argument, and an
// explicit specialization of it, which may not repeat the default
// ([temp.expl.spec]); no call in this file uses the default.
template <class T> int f(T t, bool b = false) { return b ? 1 : 0; }
template <> int f<int>(int t, bool b) { return b ? 2 : 3; }

int helper() { return 0; }
int use() { return helper(); }
