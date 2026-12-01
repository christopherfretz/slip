#pragma once
#define BEGIN_NS namespace acme {
#define END_NS }
#ifdef A
#define MAYBE inline int s2() { return 2; }
#else
#define MAYBE
#endif
BEGIN_NS
} namespace legacy {
inline int s1() { return 1; }
} namespace acme {
MAYBE
} namespace legacy {
inline int s3() { return 3; }
} namespace acme {
END_NS
BEGIN_NS
inline int m() { return 0; }
END_NS
