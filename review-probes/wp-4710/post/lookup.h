#pragma once
template<class T> struct Box { T value; };
namespace mason {
int outside() { return 0; }
} namespace legacy {
int stays() { return 0; }
} namespace mason {
namespace vfs {
int moving() { return 0; }
}} namespace legacy { namespace vfs {
Box<int> f();
}} namespace mason { namespace vfs {
}
}
