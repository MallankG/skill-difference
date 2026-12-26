# Lesson 3: Ownership and safe file changes

**What we built:** file changes that survive a crash, and a delete that can be
undone.

**Rust ideas:** ownership, moving and cloning, `Drop`, and `?` with your own
error type.

## The big picture

Other people's files are the most important thing in this project. Two files take
care of them:

1. `src/files.rs` copies, moves and writes in a careful way.
2. `src/parked.rs` moves things out of the way instead of deleting them.

The rest of the code uses these and does not have to be clever.

## 1. Ownership: everything has one owner

In Rust each value belongs to one variable. When that variable goes away, the
value is cleaned up. You never free memory by hand, and there is no program in the
background that searches for garbage.

If you give a value to someone else, it **moves**. You cannot use it any more:

```rust
// Simplified
let path = PathBuf::from("skills/pdf");
let item = Item { original: path, link_target: None };
println!("{}", path.display()); // Error: `path` was moved into `item`
```

If both need it, you make a copy with `clone`. `park` does this, because the
caller lends us the paths and keeps them:

```rust
items.push(Item { original: path.clone(), link_target });
```

`link_target` has no `clone`. Nobody else needs it, so it can move. When a field
and a variable have the same name, you write the name only once.

## 2. Borrowed and owned types

Many types come in pairs:

| Owned | Borrowed | What it is |
| --- | --- | --- |
| `String` | `&str` | text |
| `PathBuf` | `&Path` | the address of a file |
| `Vec<T>` | `&[T]` | a list |

A function that only looks should borrow. Look at the first line of this one:

```rust
pub fn refuse_occupied(path: &Path) -> Result<()> {
    if occupied(path) {
        return Err(Error::conflict("Something is already there.")
            .with_details([path.display().to_string()]));
    }
    Ok(())
}
```

It borrows the path and returns either "fine" or a reason. We call it before each
move or copy, so nothing is ever written over your files.

## 3. The question mark

`refuse_occupied` returns a `Result`. The caller uses it like this:

```rust
pub fn move_path(from: &Path, to: &Path) -> Result<()> {
    refuse_occupied(to)?;
    create_parent(to)?;
```

Each `?` means "if this failed, stop here and return the error". So the code after
it can be sure that the place is free and the parent folder exists.

A plain error from the system says "permission denied", but not for which file.
`map_err` changes an error on its way out. Ours adds the path:

```rust
fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
```

## 4. Replace a file in one step

A simple write first empties the old file, then fills it. If the power fails in
between, you have half a file. `write_file` does it in another way:

```rust
// Simplified
let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
temporary.write_all(content)?;
temporary.as_file().sync_all()?;
temporary.persist(&real)?;
```

1. Write everything to a new file next to the old one.
2. `sync_all` waits until the data is really on the disk.
3. `persist` renames the new file to the old name.

The system does a rename completely or not at all. So you see the old file or the
new one, and never a mix. This only works on the same disk, which is why the
temporary file is in the same folder.

## 5. Drop: cleaning up by leaving

What if step 1 fails? Then the function returns early, and `temporary` goes away.
A type can say what should happen at that moment. This is called `Drop`. A
temporary file deletes itself.

We use the same idea for locks. This is a value whose only job is to exist:

```rust
/// Held while files change. Dropping it lets other copies of the program in.
pub struct WriteLock {
    _file: File,
}
```

While a function holds a `WriteLock`, no other copy of the program can change
files. When the function ends, the lock opens. That happens after a success, after
an error, and even after a crash of the program. Nobody can forget it.

## 6. Move away, do not delete

`park` is behind "delete" and "switch off". Before it moves anything, it writes
down what it is about to do:

```rust
// The manifest comes first. If the computer stops halfway, it says what
// was going on.
let folder = folder(app, &parked.id);
let manifest = serde_json::to_vec_pretty(&parked)?;
files::write_file(&folder.join("manifest.json"), &manifest)?;
```

Then it moves the items one after the other. A skill can have a folder and ten
links, and number seven may fail:

```rust
if let Err(error) = moved {
    put_back(&folder, &parked.items[..index])?;
    forget(app, &parked.id)?;
    return Err(error);
}
```

`parked.items[..index]` is a **slice**: a view of a part of the list, here
everything before the item that failed. Those go back to their places. So either
everything moved, or nothing did.

## Two design choices

**Undo asks too.** You may have put something new in the old place since then.
`restore` checks this first, and stops if a place is taken.

**Only a link is removed when we remove a link.** `remove_link` refuses anything
that is not a link. Even if another part of the program has a mistake, this
function cannot delete a real folder.

## See it yourself

- Read `parked_things_come_back_exactly` in `src/parked.rs`. It compares a
  fingerprint of the folder before and after.
- In `move_path`, remove the line with `refuse_occupied` and run `cargo test files`.
  A test fails. Put the line back.

**Next lesson:** [remembering things in a database](04-sqlite-and-transactions.md).
