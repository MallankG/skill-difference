# Lesson 2: Modules and the command line

**What we built:** one library that both the page and the terminal use, and
commands with options and a help text.

**Rust ideas:** modules, `pub`, crates, attributes and derive.

## The big picture

A program with 15,000 lines in one file is hard to work with. So the code is
split into **modules**. A module is a named box of code. Most of ours have one
job each:

- `scan` finds skills.
- `library` installs, links and deletes them.
- `usage` counts how often they are used.

The page and the command line are thin layers on top. They ask the same modules,
so a rule such as "ask before you delete an edited file" exists only once.

## 1. Modules: one box per job

`src/lib.rs` lists the modules. This is a part of it:

```rust
pub mod library;
pub mod market;
pub mod mcp;
```

`pub mod library;` tells Rust to read `src/library.rs`. Unlike in many other
languages, a file that is not listed is not part of the program at all.

A module can have modules inside. `src/library.rs` starts like this:

```rust
mod adopt;
mod change;
mod deploy;
mod move_library;
mod places;
mod remove;
```

These are the files in the folder `src/library/`. There is no `pub` in front, so
only the library itself can use them.

## 2. Pub: decide what others may use

Everything in Rust is private until you say `pub`. The library opens only a few
doors:

```rust
pub use adopt::adopt;
pub use change::{edit_file, replace, restore_version, versions};
pub use deploy::{deploy, undeploy};
```

`pub use` offers something from an inner module under the outer name. Other code
writes `library::deploy` and does not need to know that a file `deploy.rs`
exists. We can move code around inside without breaking anyone.

There is also `pub(crate)`. It means "everyone in this project, but nobody
outside".

## 3. Crates: code from other people

`Cargo.toml` lists the crates we use:

```toml
clap = { version = "4.6.10", features = ["derive"] }
```

`Cargo.lock` stores the exact version of every crate. That way everybody builds
the same program.

Each crate is code that we have to trust, so the list is short. We use a crate
for hard things, such as SQLite or web requests, and write small things ourselves.

## 4. Derive: let the compiler write code

The crate `clap` reads what you type in the terminal. We only describe what we
want:

```rust
// Simplified
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Print JSON for scripts
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}
```

The lines with `#[...]` are **attributes**. They are notes for the compiler or for
a crate. `#[derive(Parser)]` says: write the code that turns text into a `Cli`.

So `--json` sets `json` to `true`. The comment with three slashes becomes the
help text, and `--version` works without any code from us.

The commands are an enum, because a person always chooses one of them:

```rust
// Simplified
#[derive(Subcommand)]
enum Command {
    /// List every skill
    List,
    /// List the supported agents and show which are installed
    Agents,
}
```

In lesson 1 you saw that `match` must handle every choice of an enum. It helps
here too: a new command without code to run it does not compile.

## 5. Main: small on purpose

`main` starts the work and reports how it ended:

```rust
// Simplified
fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("Error: {message}");
            ExitCode::FAILURE
        }
    }
}
```

`()` is called **unit**. It means "nothing to report". The `ExitCode` tells other
programs whether it worked, so a script can stop after a failure.

`eprintln!` writes to a separate channel for errors. With `--json`, the normal
channel holds only JSON, and scripts can read it without trouble.

## Two design choices

**The library never prints.** It returns values and errors. The terminal shows
them as text, the page shows them as a dialog, and a test can simply compare them.

**The home folder is handed in.** `App::open(home)` gets the folder as a value
and never looks it up. A test hands in an empty temporary folder, so it cannot
touch your real skills by mistake.

## See it yourself

- Run `cargo run -- --help`, and compare the text with the comments in the code.
- Run `cargo doc --open --no-deps`. Rust builds a website from the `///` comments.

**Next lesson:** [ownership, and changing files without losing any](03-ownership-and-safe-files.md).
