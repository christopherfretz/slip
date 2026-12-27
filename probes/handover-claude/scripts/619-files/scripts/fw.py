D='struct Tag { };\nconstexpr int flag(Tag);\ntemplate <class T> struct K { friend constexpr int flag(Tag) { return 1; } };\nnamespace acme { int hit(const K<int> &); }\n'
S='namespace legacy { struct E { int v; }; }\nstatic_assert(!C<legacy::E>);\nint seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];\nint main() { return sizeof(seen) / sizeof(int); }\n'
P={'gcc':(D+'template <class T> concept C = requires (T t) { static_cast<T &>(sizeof(T)) + hit(t); };\n',S),
'clang':(D+'template <class T, class U> concept Is = true;\nint fx();\ntemplate <class T> concept C = requires (T t) { { fx() } noexcept -> Is<decltype(hit(t))>; };\n',S)}
