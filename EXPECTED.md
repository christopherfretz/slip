# r3-substituted-default-argument: an alias whose root comes from substituted default arguments

`pre/a.cpp` and `post/a.cpp` are libstdc++'s `std::visit` return type
(`std::__detail::__variant::__visit_result_t`) in small, with no standard
headers. The post image only moves `legacy::g` to `acme::v2::g`. See
`COMMAND` for the compile and dump commands. `kiln-dump-pre.txt` is the dump at
Kiln 4b1053ef5, the pin of Slip main. The post image's `keys` lines are
identical.

## The key

- Alias key `alias:kit::result_t@7:26<type-parameter-0-0>`, that is
  `kit::result_t<V> = get_t<0, V>`. It is opened at `visit`'s return type
  (`place=written:template@8:20`).
- It delegates to the default-argument key
  `default:kit::get_t@6:7<0, type-parameter-0-0, decltype(kit::as(*(type-parameter-0-0 *)nullptr))>#3`.
  That is the substitution of `get_t`'s fourth parameter `T = alt_t<N, A>`,
  with `N = 0`, `V = V` and `A` defaulted.
- Record view: the substitution key's root (spec/ast.md §18.14.10) and its
  spelling record `KeySpelling` with the `WrittenRefs::subst_spellings` items
  (§18.14.13, Kiln WP-5118). The alias site's converted arguments are in
  `TypeContext::alias_converted_info` (Kiln WP-5197).

## What Kiln answers today (4b1053ef5)

```
keys  key=alias:kit::result_t@7:26<type-parameter-0-0> rows=0 unaccounted=0 cert=1
keys  key=alias:kit::result_t@7:26<type-parameter-0-0> delegation=default:kit::get_t@6:7<0, type-parameter-0-0, decltype(kit::as(*(type-parameter-0-0 *)nullptr))>#3
keys  key=alias:kit::result_t@7:26<type-parameter-0-0> place=written:template@8:20
keys  key=alias:kit::result_t@7:26<type-parameter-0-0> root[0]=typename alt<0, decltype(kit::as(*(V *)nullptr))>::type
keys  key=alias:kit::result_t@7:26<type-parameter-0-0> spelling arg[0]=written:V
keys  key=alias:kit::result_t@7:26<type-parameter-0-0> spelling decltype[0.0]=written:decltype(kit::as(*(V *)nullptr)) @5:46
keys  key=default:kit::get_t@6:7<...>#3 root[0]=kit::alt_t<0, decltype(kit::as(*(V *)nullptr))>
keys  key=default:kit::get_t@6:7<...>#3 spelling arg[0]=written:0
keys  key=default:kit::get_t@6:7<...>#3 spelling arg[1]=written:V
keys  key=default:kit::get_t@6:7<...>#3 spelling arg[2]=canonical-only:default
keys  key=default:kit::get_t@6:7<...>#3 spelling arg-decltype[2.0]=written:decltype(kit::as(*(V *)nullptr)) @5:46
keys  key=default:kit::get_t@6:7<...>#3 spelling decltype[0.0]=written:decltype(kit::as(*(V *)nullptr)) @5:46
```

(The default key's name is shortened to `<...>` here. The full lines are in
`kiln-dump-pre.txt`.)

- **Alias key.** Its root is the canonical end of the alias chain,
  `typename alt<0, decltype(...)>::type`, reached through
  `get_t` → `T` → `alt_t` → `alt<N, V>::type`.
  - The root's `decltype` already has a written spelling, `decltype[0.0]`,
    found through the delegation.
  - The converted value `0` in the root's `alt<0, ...>` has no item of its
    own on this key. Its written source is only on the delegated default
    key, as `arg[0]=written:0`, and in that key's sugared root `alt_t<0, ...>`.
- **Default key.** `arg[2]`, the defaulted `A`, is `canonical-only:default`:
  the record does not keep the sugared argument. Its `decltype` is
  `written` (`arg-decltype[2.0]`). The root `kit::alt_t<0, decltype(...)>`
  is sugared: it is `T`'s default as written, after substitution.

## What the as-substituted, written-form default arguments read

With `V` from `result_t<V>` and `N := 0` from `get_t<0, V>` (the template-id at 7:37, its `0` at 7:43):

- `A` = `decltype(kit::as(*(V *)nullptr))`, as written at 5:46
  (`class A = decltype(kit::as(*(V *)nullptr))`).
- `T` = `kit::alt_t<0, decltype(kit::as(*(V *)nullptr))>`, that is
  `alt_t<N, A>` as written at 5:81, with `N := 0` (the `0` written at
  7:43) and `A` as above.

So the alias key's root `typename alt<0, decltype(...)>::type` should resolve,
item by item, to written sources:

| Item | Written source |
|---|---|
| `0` | the `0` of `get_t<0, V>` at 7:43, through `N` |
| `decltype(...)` | 5:46, through `A` |

A client should get this from the key's own record or from a stated link,
without re-substituting the default arguments.

## The item requested

A spelling item for each converted value inside a key's root, the counterpart of the
existing `decltype[i.j]` items, on the alias key's own record. On this repro, in the
dump's notation:

```
keys  key=alias:kit::result_t@7:26<type-parameter-0-0> spelling converted[0.0]=written:0 @7:43
```

That is: root `0`, the first converted value in the root
(`typename alt<0, decltype(...)>::type`), is the `0` written at 7:43 (through `get_t`'s
`N`). The item's index and position follow the `decltype[i.j]` numbering of the same
root. Together with the existing `decltype[0.0]=written:... @5:46`, every
non-dependent piece of the alias key's root then has a written source on its own record.
A value with no written source (a default that is itself a literal in the template
head, for instance) would read `written:<text> @<its position in the default>`. A value
Kiln cannot trace reads `canonical-only:<reason>`, as `arg[i]` does today.
