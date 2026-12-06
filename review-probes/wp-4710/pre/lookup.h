#pragma once
template<class T> struct Box { T value; };
namespace legacy {
int outside() { return 0; }
int stays() { return 0; }
namespace vfs {
int moving() { return 0; }
Box<int> f();
}
}
