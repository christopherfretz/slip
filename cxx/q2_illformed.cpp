struct X {};
enum E { e0 };
using N = decltype(nullptr);
#if CASE == 1
int operator+(X*, int);                 // pointer to class: needs a class/enum param
#elif CASE == 2
bool operator==(N, N);                  // nullptr_t
#elif CASE == 3
bool operator==(X (&)[3], X*);          // reference to array of class
#elif CASE == 4
int operator->*(X*, int X::*);          // ->* on pointer + member pointer
#elif CASE == 5
int operator,(X*, X*);                  // comma on pointers
#elif CASE == 6
bool operator&&(bool, bool);            // && on builtins
#elif CASE == 7
int operator+(void (&)(), int);         // function reference
#elif CASE == 8
int operator+(int X::*, int);           // member pointer
#elif CASE == 9
using EE = E;
int operator+(EE, X*);                  // typedef of enum: allowed (control)
#endif
int main() {}
