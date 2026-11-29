struct R { int* begin(); int* end(); };
R r;
auto f() { return []{ for (int x : ([]{ for (int x : ([]{ for (int x : (r)) {} return r; }())) {} return r; }())) {} return r; }(); }
