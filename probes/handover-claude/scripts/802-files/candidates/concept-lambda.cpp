namespace target { struct E {}; }
template<class T, auto F> concept C = F(0) == 7;
int required() { return C<int, [](int) { return 7; }> ? 7 : 50; }
int required2() { return C<int, [](int) { return 50; }> ? 7 : 50; }
