#pragma once
namespace legacy {
struct Target { int x; };
}
#ifdef FOR_A
inline int only_in_a() { return legacy::Target{1}.x; }
#endif
#ifdef NEVER_SET
inline int never_parsed() { return legacy::Target{2}.x; }
#endif
