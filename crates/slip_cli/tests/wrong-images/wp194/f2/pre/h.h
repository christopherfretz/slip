#pragma once
#define BEGIN_NS namespace legacy {
#define END_NS }
#ifdef A
#define MAYBE inline int s2() { return 2; }
#else
#define MAYBE
#endif
BEGIN_NS
inline int s1() { return 1; }
MAYBE
inline int s3() { return 3; }
END_NS
BEGIN_NS
inline int m() { return 0; }
END_NS
