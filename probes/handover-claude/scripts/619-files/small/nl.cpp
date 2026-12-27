int k() { return [](int x) requires true { return x; }(1); }
