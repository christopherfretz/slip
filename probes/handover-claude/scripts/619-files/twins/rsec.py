import re,pathlib
H=pathlib.Path('/usr/include/c++/14/ranges').read_text()
S=re.findall(r'^#ifdef (__cpp_lib_ranges_\w+)',H,re.M)
Pre='namespace legacy { struct E { int v; }; }\nint u() { return legacy::E{7}.v; }\nint main() { return u(); }\n'
P={'full':(H,Pre)}
for s in S: P['only_'+s[17:]]=(re.sub(r'^#ifdef (__cpp_lib_ranges_\w+)',lambda m:m[0] if m[1]==s else '#if 0',H,flags=re.M),Pre)
P['none']=(re.sub(r'^#ifdef (__cpp_lib_ranges_\w+)','#if 0',H,flags=re.M),Pre)
