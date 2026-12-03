namespace std { struct __va_list; }
void f(__builtin_va_list a){ std::__va_list *b = &a; }
namespace legacy { int g(); }
