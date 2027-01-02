static const int y9 = 9;
namespace acme { inline const int *const tab[] = {&y9}; }
int g() { return *acme::tab[0]; }
