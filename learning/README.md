# Learn Rust with this project

These nine lessons explain how Skill Difference is built, one idea at a time. They are for people who can already program a little, in any language. You do not need to know Rust.

| Lesson | What you see in the project | Rust ideas |
| --- | --- | --- |
| [1. Scanning folders](01-scanning-folders.md) | Finding every skill | structs, enums, `Option`, `Result`, `match`, borrowing |
| [2. Modules and the command line](02-modules-and-commands.md) | One library, two ways to use it | modules, `pub`, derive, crates |
| [3. Ownership and safe file changes](03-ownership-and-safe-files.md) | A delete that can be undone | ownership, moves, `Drop`, `?` |
| [4. SQLite and transactions](04-sqlite-and-transactions.md) | Remembering things without mistakes | `Mutex`, guards, lifetimes of locks |
| [5. Iterators and big logs](05-iterators-and-big-logs.md) | Counting how often a skill was used | iterators, closures, `BufReader` |
| [6. Traits, serde and enums in data](06-traits-serde-and-enums.md) | JSON in and out, and secrets that stay secret | traits, `impl`, derive, `From` |
| [7. Running other programs safely](07-running-other-programs.md) | Using Git with addresses from strangers | `Command`, `Duration`, conditional compiling |
| [8. Async and the web server](08-async-and-the-web-server.md) | The local page | `async`, `Arc`, threads |
| [9. Testing](09-testing.md) | Proving that nothing gets lost | unit and integration tests, test helpers |

## How to read them

Keep the named file open next to the lesson. Code in a lesson is copied from the project. When a block starts with `// Simplified`, we left something out to make it easier to read.

After each lesson, change something small, run `cargo test`, and see what breaks. This is safe: tests work in temporary folders and never touch your own skills.

For the language itself, [the Rust book](https://doc.rust-lang.org/book/) is free and very good.

## Words you will meet

- **Crate:** a package of Rust code. Our program is one, and the libraries it uses are others.
- **Cargo:** Rust's tool that downloads crates, builds the program and runs the tests.
- **Compile:** turn the code into a program. Rust finds many mistakes in this step, before the program ever runs.
