# Lesson 1: Scanning folders

**What we built:** a command that finds every skill on your computer.

**Rust ideas:** structs, enums, `Option`, `Result`, `match` and borrowing.

## The big picture

The scan has four steps, one per file:

1. `src/agents.rs` loads the 59 AI tools and the folders each one reads.
2. `src/scan.rs` looks inside those folders for skills.
3. `src/metadata.rs` reads the name and description at the top of each `SKILL.md`.
4. `src/main.rs` reads your command and prints the result.

The first three form a **library**: code other programs can use. `main.rs` is a
small program on top. The web page uses the same library, so both always agree.

## 1. Struct: a group of named values

A **struct** describes what one thing is made of. This is a shorter version of
`Skill` in `src/scan.rs`:

```rust
// Simplified
pub struct Skill {
    pub name: String,
    pub description: Option<String>,
    pub files: u64,
}
```

- `String` is text.
- `u64` is a whole number that cannot be negative.
- `pub` means code in other files can use it.

## 2. Option: a value that may be missing

Some skills have no description. Many languages use `null` for that, and
programs crash when someone forgets to check. Rust has no `null`. It has
`Option`, which is always one of two things:

- `Some("Works with PDFs")`: there is a value.
- `None`: there is no value.

Rust makes you handle `None` before you can use the text. This line picks the
folder's name when a skill has no name:

```rust
name: metadata.name.unwrap_or_else(|| file_name(path)),
```

`|| file_name(path)` is a **closure**, a small function without a name. It only
runs if the name is missing.

## 3. Enum: one choice from a fixed list

A skill's problem is always one of a few kinds, so `Problem` in
`src/metadata.rs` is an **enum**. It has six choices, and these are three of them:

```rust
// Simplified
pub enum Problem {
    BrokenLink,
    Unreadable(String),
    MissingName,
}
```

`Unreadable(String)` also carries text: the reason. In fact, `Option` is an enum
too, with the choices `Some` and `None`.

## 4. Match: handle every choice

The command line turns each problem into a sentence for the reader:

```rust
// Simplified
match problem {
    Problem::BrokenLink => "The link points to a folder that no longer exists".into(),
    Problem::Unreadable(reason) => format!("Could not read SKILL.md: {reason}"),
    Problem::MissingName => "The header has no name".into(),
}
```

If we add a new problem and forget it here, the program will not compile. Rust
finds the mistake before anyone runs the program.

## 5. Result: work that can fail

Reading a folder can fail. It may not exist, or you may not have permission.
Rust returns a `Result`: `Ok` with the value, or `Err` with the reason.

```rust
// Simplified
let entries = match sorted_entries(folder) {
    Ok(entries) => entries,
    Err(error) if error.kind() == io::ErrorKind::NotFound => return,
    Err(error) => { /* remember the problem, then stop reading this folder */ }
};
```

A missing folder is normal, because nobody has all 59 tools. So we skip it
quietly. Any other failure goes in the report, so you know something was missed.

You will also see `?`, as in `fs::read_dir(folder)?`. It means "if this failed,
stop here and give the error to whoever called me".

## 6. Borrowing: look without taking

In Rust, each value has one **owner**. When the owner is finished, the memory is
freed. You can lend a value to a function with `&`:

```rust
pub fn scan(home: &Path, agents: &[Agent]) -> Report
```

`&[Agent]` means "let me look at this list of agents". `scan` can read the list
but cannot change it, and the caller still owns it afterwards.

`&mut` lends a value and allows changes. The scanner's functions take
`&mut self` because they add each skill they find to the scanner's own list.

## Two design choices

**Each skill is listed once.** Two tools can link to the same folder. A **link**
is a small file that points to another place. We follow it to the real folder
and use that address as the key in a `BTreeMap`, a sorted table of keys and
values. The same key always leads to the same skill.

**A link cannot trap us.** A link can point back to its own parent folder. If we
followed it, we would go round forever. The scanner opens a link only when it
leads straight to a skill, and never searches deeper through one.

## See it yourself

- Run `cargo run -- list` to scan your computer and list your skills. It changes
  none of them.
- Run `cargo test --test scan` to run the 16 tests of the scanner. They build small
  pretend home folders, scan them and check the results.

**Next lesson:** [splitting code into modules, and commands with options](02-modules-and-commands.md).
