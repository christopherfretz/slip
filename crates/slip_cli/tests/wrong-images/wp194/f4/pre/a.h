#pragma once
#define BEGIN_NS namespace __attribute__((visibility("hidden"))) legacy {
#define END_NS }
BEGIN_NS
int m() { return 1; }
int s() { return 2; }
int m2() { return 3; }
END_NS
