# WP-674 Start-up and shutdown order beyond variables

`legacy::E` moves to `acme`. The call `hit(E{})` then looks at one more candidate, `acme::hit(const K<int> &)`, and completes `K<int>` there, earlier in the source file than before. That instantiates one specialization of a template ahead of another one, and the order of the two in the object file changes. No failed lookup is involved, and no name in the moved code changes its meaning.

The three programs differ in what the reordered entity is. None of them is a variable with a dynamic initializer:

| Program | Reordered entity |
|---|---|
| `constructor_function` | two specializations of a function template with `__attribute__((constructor))` |
| `destructor_function` | two specializations of a function template with `__attribute__((destructor))` |
| `named_section` | two specializations of a static data member with `__attribute__((section("regset"), used))`, read through `__start_regset` |

Values before -> after, the same at C++20 and C++23 (each program returns 7 before the move):

| Program | clang++ 19 | g++ 13 | g++ 14 | g++ 16.1 |
|---|---|---|---|---|
| `constructor_function` | 7 -> 50 | 7 -> 50 | 7 -> 50 | 7 -> 50 |
| `destructor_function` | 7 -> 50 | 7 -> 50 | 7 -> 50 | 7 -> 50 |
| `named_section` | 7 -> 7 | does not link, before or after | 7 -> 50 | 7 -> 50 |

`named_section` with g++ 13: the linker finds no `__start_regset`, in the original as well, so that compiler says nothing about the move.

Slip publishes **every program, in every mode**, and verify accepts the image: main 3d68afcb99 (old loop and `--site-ladders`) and the judged engine (06efae226d, `--judged-control`). The compile command names clang++-19. Front-end pin 93c1f65b63.

A list of what runs or is laid out at start-up therefore needs these entities as well as variables: functions with the constructor or destructor attribute, and entities placed in a named section, each in the order of emission.

Files: `<program>/` is the original, `after/<program>/` the image that the judged engine publishes at C++20. `run.py` moves and builds everything again:

    SLIP=<slip binary> MODES="old ladders" python3 run.py
