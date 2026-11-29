int g(int);
int f() { g(1); int arr[2] = {1, 2}; auto [b, a] = arr; return a; }
