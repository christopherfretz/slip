int g(int);
decltype(auto) f(int& x) { g(1); return (x); }
