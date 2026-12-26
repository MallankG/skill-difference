# Lesson 9: Testing

**What we built:** more than 270 tests that try to lose your files, and fail to.

**Rust ideas:** unit tests, integration tests, helpers, and `#[cfg(test)]`.

## The big picture

This program moves and deletes files. A mistake can cost somebody their work. We
cannot be careful enough by reading the code, so we let the computer check it after
each change.

Testing is built into Rust. `cargo test` finds every function marked with `#[test]`
and runs it. A test passes when it ends without a **panic**, which is Rust's word
for stopping at once because something is badly wrong.

## 1. Two kinds of tests

**Unit tests** are in the same file as the code. They can also test private
functions:

```rust
#[test]
fn slugs_are_safe_folder_names() {
    assert_eq!(slug("PDF Tools!").as_deref(), Some("pdf-tools"));
    assert_eq!(slug("../../etc").as_deref(), Some("etc"));
    assert_eq!(slug("CON").as_deref(), Some("skill-con"));
    assert_eq!(slug("..."), None);
    assert_eq!(slug("日本語").as_deref(), Some("日本語"));
}
```

`assert_eq!` panics when the two sides differ, and shows both. The tests are in a
module marked `#[cfg(test)]`, so they are not part of the finished program.

**Integration tests** are in the folder `tests/`. They see only what is `pub`, like
any other user of the library. Most of our tests are of this kind, because they
check what a person would notice.

## 2. A pretend home folder

Each test gets a new empty folder:

```rust
/// A home folder with these agents installed.
fn new(agent_folders: &[&str]) -> Self {
    let home = TempDir::new().unwrap();
    for folder in agent_folders {
        fs::create_dir_all(home.path().join(folder)).unwrap();
    }
    World { app: App::open(home.path()).unwrap(), _home: home }
}
```

`TempDir` deletes its folder when it is dropped (lesson 3). That is why `World`
keeps `_home`, although nobody reads it. Without it, the folder would be gone before
the test starts.

`unwrap()` takes the value out of a `Result` and panics if there is none. In a test
this is right: a failure should stop it. In the program itself we handle the error.

## 3. Compare everything

A test could check that the deleted folder is back. But what about the links, the
tags, the older versions? It is easy to forget one. So `state()` in
`tests/library.rs` collects every file and every row, and we compare all of it:

```rust
// Simplified
let before = world.state();
let parked = library::delete(&world.app, &ids, NO).unwrap();
library::undo(&world.app, &parked.id).unwrap();
assert_eq!(world.state(), before);
```

If a new feature adds something that undo forgets, this test finds it, although
nobody thought of it when writing the test.

## 4. Break things on purpose

The interesting question is what happens when something fails halfway. This helper
makes the database refuse one kind of change:

```rust
/// Makes the database refuse one kind of change, to test failures.
fn break_table(&self, change: &str, table: &str) {
    self.sql(&format!(
        "CREATE TRIGGER broken BEFORE {change} ON {table}
         BEGIN SELECT RAISE(ABORT, 'broken for a test'); END;"
    ));
}
```

Then a test can check that a failed install leaves nothing behind:

```rust
world.break_table("INSERT", "library");
fails(library::install(&world.app, &from, None, local()), Code::Database);
assert_eq!(world.state(), before);
world.repair_table();
library::install(&world.app, &from, None, local()).unwrap();
```

The last line matters as well: after the problem is gone, it works again.

## 5. A helper that points to the right line

`fails` checks that something went wrong in the expected way:

```rust
#[track_caller]
fn fails<T>(result: Result<T, Error>, code: Code) -> Error {
    match result {
        Ok(_) => panic!("expected {code:?}, but it worked"),
        Err(error) => {
            assert_eq!(error.code, code, "{error}");
            error
        }
    }
}
```

`<T>` makes the function **generic**: it works for a `Result` with any type inside.
`#[track_caller]` makes a failure show the line of the test, not the line in this
helper.

## 6. Other checks

- `cargo fmt` gives all code the same look, so nobody discusses it.
- `cargo clippy` finds code that works but is strange or slow.
- GitHub runs all tests on Linux, macOS and Windows. Paths, links and locked files
  behave differently on each.

## Two design choices

**The name of a test is a sentence.** `restoring_never_overwrites` says what must be
true. When it fails, you know what broke before you read any code.

**No real network.** Tests for Git make small repositories in a temporary folder. So
they work offline, and they do not fail because a server is slow.

## See it yourself

- Run `cargo test --test library undo` to run only tests with "undo" in the name.
- Choose a line in `src/library/remove.rs`, remove it and run the tests. If none
  fails, you have found a missing test. We would love to have it: see
  [how to contribute](../CONTRIBUTING.md).

This was the last lesson. A good next step is a small change of your own, such as a
missing agent or a clearer error message.
