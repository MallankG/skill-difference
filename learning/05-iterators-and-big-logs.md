# Lesson 5: Iterators and big logs

**What we built:** a counter that reads the logs of your agents and finds each use
of a skill.

**Rust ideas:** iterators, closures, `BufReader`, `let ... else` and function
pointers.

## The big picture

Some agents write everything they do into log files. Each line is one JSON value.
These files can be very big, so two rules matter:

1. Never load a whole file into memory.
2. Never read the same part twice.

`src/usage/log_files.rs` reads the lines. `claude.rs`, `codex.rs` and `pi.rs` in the
same folder know what the lines of each agent mean.

## 1. Read line by line

`BufReader` takes a big piece from the disk and hands it out in small parts:

```rust
let mut reader = BufReader::with_capacity(256 * 1024, &file);
let mut line = Vec::new();
```

Then a loop reads one line at a time into the same `line`:

```rust
// Simplified
loop {
    line.clear();
    let length = reader.read_until(b'\n', &mut line)?;
    if length == 0 || !line.ends_with(b"\n") {
        break;
    }
    read_to += length as u64;
    read_line(&String::from_utf8_lossy(&line), format, &mut state, saved, collected);
}
```

`clear` empties the line but keeps its memory, so we do not ask for new memory a
million times.

Why the check for `\n` at the end? The agent may be writing at this very moment.
A line without an end is not finished. We leave it for the next time.

## 2. Continue where you stopped

`read_to` is the number of bytes we have read. It is saved with the counts, in the
transaction from lesson 4. Next time we jump there:

```rust
file.seek(SeekFrom::Start(start))?;
```

But the file may have been replaced by another one with the same name. So we also
save a fingerprint of the 256 bytes before the stopping point. If it does not
match, we start again from the beginning.

## 3. Look before you parse

Turning text into JSON is slow, and most lines have nothing to do with skills. A
quick search in the text comes first:

```rust
fn is_interesting(line: &str, state: &LogState) -> bool {
    line.contains("\"Skill\"")
        || line.contains("<command-name>")
        // The person's next message ends the wait for Claude's own call.
        || (state.typed.is_some() && line.contains("\"user\""))
}
```

Only interesting lines are parsed. If that fails, we skip the line:

```rust
let Ok(value) = serde_json::from_str::<Value>(line) else { return };
```

This is **let-else**. It means: if the result is `Ok`, take the value out. If not,
do what is in the braces, which must leave the function.

## 4. Iterators: a chain of small steps

An **iterator** gives you one item after the other. You connect steps to it, and
each step does one thing. This one finds the entries of a list that are text:

```rust
Value::Array(parts) => parts.iter().filter_map(|part| part.get("text")?.as_str()).collect(),
```

- `iter()` walks through the list and only borrows it.
- `filter_map` changes each item, or drops it when the answer is `None`.
- `collect()` puts what is left into a new list.

`|part| ...` is a closure, as in lesson 1. Inside it, `?` works for `Option` too:
no `"text"`, no item.

Iterators are **lazy**. Nothing happens until something at the end asks for items,
such as `collect`, `sum` or a `for` loop. So a chain does not build a list between
the steps.

Some steps you will see often:

| Step | What it does |
| --- | --- |
| `map` | changes each item |
| `filter` | keeps some items |
| `find` | gives the first that fits, then stops |
| `any`, `all` | answers yes or no, and stops as soon as it knows |
| `flat_map` | turns each item into several |
| `chain` | adds a second iterator behind the first |

## 5. Functions as values

All these agents use the same reader, but their lines differ. So each agent hands
in its own functions:

```rust
pub struct Format {
    /// Folders inside home. Folders inside them are read too.
    pub folders: &'static [&'static str],
    /// A quick look at the text of a line. Reading JSON is slow, and most lines
    /// have nothing to do with skills.
    pub is_interesting: fn(&str, &LogState) -> bool,
    pub read_line: fn(&Value, &mut LogState) -> Vec<Found>,
}
```

`fn(&str, &LogState) -> bool` is the type of a function. And this is all that the
reader needs to know about Claude Code:

```rust
pub const FORMAT: Format = Format { folders: &[".claude/projects"], is_interesting, read_line };
```

`'static` means that the value lives as long as the program, because it is part of
it.

## 6. Do not trust a log

A log can contain anything, also a sentence from a private conversation. So a name
must look like a name before we save it:

```rust
let few_words = name.split_whitespace().count() <= 6;
let fits = !name.is_empty() && name.chars().count() <= 80 && few_words;
(fits && name.chars().all(is_allowed)).then(|| name.to_string())
```

`then` turns yes or no into an `Option`: `Some(name)` for yes, `None` for no.

## Two design choices

**Exact or estimate.** Claude Code writes down each use of a skill. Codex does not,
so we count how often it opened a `SKILL.md`. That is a guess, and the page says so.
An enum called `Quality` carries this from here to the screen.

**One bad file does not stop the others.** If a log cannot be opened, the rest is
still counted.

## See it yourself

- Run `cargo test --test usage`. The tests write small logs and count them.
- Read `no_text_from_conversations_is_saved` in `tests/usage.rs`. It puts a secret
  into a log and then searches our whole data folder for it.

**Next lesson:** [traits, and turning values into JSON](06-traits-serde-and-enums.md).
