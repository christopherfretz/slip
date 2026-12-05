#define F(...) __VA_ARGS__
F(X a::
#define X namespace a::inline
legacy { constexpr int g(int) { return 2; } })
