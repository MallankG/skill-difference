# Lesson 6: Traits, serde and enums in data

**What we built:** values that turn into JSON and back, clear errors, and secrets
that cannot be printed by mistake.

**Rust ideas:** traits, `impl`, derive, `From`, and enums as data.

## The big picture

The page is written in TypeScript and the program in Rust. They talk in **JSON**,
a text form that both understand. The crate `serde` turns our structs into JSON
and back. The name is short for "serialize" (value to text) and "deserialize" (text
to value).

## 1. Traits: things a type can do

A **trait** is a named ability. `Display` means "can be shown to a person", and
`Clone` means "can be copied". A type gets an ability with `impl`:

```rust
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        for detail in &self.details {
            write!(f, "\n  {detail}")?;
        }
        Ok(())
    }
}
```

Now `println!("{error}")` works for our errors. It would work for any type with
`Display`, because `println!` asks only for the ability and not for a certain type.

If you know interfaces from other languages: traits are similar, but you can also
add your trait to types that somebody else wrote.

## 2. Derive: common abilities for free

Writing this by hand for every struct would be boring. Most traits can be derived:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Link,
    Copy,
}
```

- `Debug`: can be printed for programmers.
- `Clone`, `Copy`: can be copied. `Copy` types are copied without being asked.
- `PartialEq`, `Eq`: can be compared with `==`.
- `Serialize`, `Deserialize`: can become JSON and come back.

`rename_all = "snake_case"` sets how the names look outside. `Mode::Link` becomes
`"link"`, and any other word is refused. So no part of the program ever has to ask
"what if the mode is `lnik`?".

## 3. Enums with data, as JSON

The choices of `Problem` can carry text. JSON has no enums, so serde needs to
know what to write:

```rust
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
```

With this line, `Problem::BrokenLink` becomes `{"kind": "broken_link"}`, and
`Problem::Unreadable("no permission")` becomes
`{"kind": "unreadable", "detail": "no permission"}`. The page looks at `kind` and
knows what to say.

## 4. Safe answers for missing fields

What does the program do when the page forgets a field? This is the type for
"things the person has agreed to":

```rust
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Confirm {
    /// Other agents read the same folder and are affected too.
    pub shared: bool,
    /// Files the person edited will be moved to the trash or replaced.
    pub edited: bool,
}
```

`Default` for a `bool` is `false`. So a missing field means "did not agree", and
the program asks. When something is missing, choose the answer that cannot hurt.

## 5. From: one error type for all

Files, the database and JSON have their own error types. We want one. `From`
explains how to turn one type into another:

```rust
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::new(Code::Database, format!("Saved data problem: {error}"))
    }
}
```

The `?` operator uses it without being asked. After a database call, `?` turns a
database error into our own error. That is why the code in lesson 4 can use `?` on
every line.

For files we did not write `From`. A file error does not say which file it was
about, so we force ourselves to add the path with `Error::io`.

## 6. An ability that is missing on purpose

MCP servers often need secret keys. Look at what is not in this list:

```rust
/// One server as the page sees it. There is no `Debug` on purpose: a server
/// that is being saved holds real secrets, and they must not reach a log.
#[derive(Clone, Serialize, Deserialize)]
pub struct McpServer {
```

Without `Debug`, nobody can print a server while searching for a mistake. It does
not compile. A rule that the compiler checks is better than a rule in a document.

For the password in a Git address we chose another way. It has `Debug`, but we
wrote it ourselves:

```rust
impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(hidden)")
    }
}
```

## Two design choices

**Make wrong values impossible.** `Place` in `src/sources/address.rs` is an enum:
everything, one branch and folder, or one skill. With three `Option` fields you
could fill in all three by mistake. With an enum you cannot.

**The agent list is data.** All 59 agents are in `data/agents.json`, not in code.
Serde turns the file into a list of `Agent`. To add an agent, you write one line and
no Rust.

## See it yourself

- Run `cargo run -- agents --json`, and compare it with the struct in
  `src/agents.rs`.
- Remove `Clone` from the `derive` line of `Mode`, and read what the compiler says.
  Its messages often contain the solution.

**Next lesson:** [running other programs without being tricked](07-running-other-programs.md).
