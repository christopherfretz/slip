09 §6.2 R4: an unqualified reference in moving code to a staying entity is
qualified with the entity's full path from the root, never a relative form.
Pre-image: read-only `legacy::sub::dep == 4` (stays); owned `legacy::sub::f()`
moves and reads `dep` unqualified.
Post-image: `dep` becomes `legacy::sub::dep` (full path from root, not `sub::dep`).
Wrong edit: leaving `dep` unqualified or writing `sub::dep` fails to compile.
