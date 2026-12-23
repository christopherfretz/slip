# A friend declared and then defined in one class template

These programs are right: moving `legacy` to `acme` changes no value. `slip verify` refuses the
first two all the same.

    template <class T> struct Inj {
        int m = 0;
        friend constexpr int flag(const Inj&);
        friend constexpr int flag(const Inj&) { return 7; }
    };

The one finding is `indeterminate` on `Inj::friend flag(const Inj<type-parameter-0-0> &)`, with
the cause `collision`: the two declarations in the template's pattern give two units with one key.

- `friend_twice`: the program above; `acme` has a function that takes `const Inj<int>&`.
- `friend_twice_not_named`: nothing in `acme` names `Inj`. Refused as well, so such a class template
  in a read-only header is enough.
- `friend_once`: control, the definition only.
- `friend_declared_only`: control, the declaration only.

`TABLE.txt`: exit before and after with clang++-19 and g++-14, and the answer of each mode; the same
at C++17, C++20 and C++23. `verify`, `migrate run` and `--site-ladders` were run at e05a4ed578, the
engine is a build with `--judged-control`. An ordinary or ladder run publishes because it takes only
a definite difference as a refusal: it counts the finding in its summary
(`units[].survey_digest_indeterminate.collision`). The engine asks for an accepted verdict, so it
rejects the move and publishes nothing.

This is not about side effects of instantiations; it was found beside those programs.
