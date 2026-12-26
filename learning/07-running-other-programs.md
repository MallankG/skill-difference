# Lesson 7: Running other programs safely

**What we built:** install and update from Git, with addresses and repositories
that we do not trust.

**Rust ideas:** `Command`, time limits, code for one system only, and errors that
help.

## The big picture

We do not speak Git's language ourselves. We start the `git` program that is
already on your computer. This has a big advantage: your sign-in works, also for
private repositories.

But it is also dangerous. The address comes from a person or a website, and the
repository was written by a stranger. The files are:

- `src/sources/address.rs` decides which addresses are allowed.
- `src/sources/git.rs` runs Git.

## 1. No shell

A **shell** is the program that reads commands in a terminal. In many languages
you start a program with one line of text, and a shell takes it apart. If the
address is `x; rm -rf ~`, the shell sees two commands.

`Command` works without a shell. You give the program and a list of arguments:

```rust
// Simplified
let mut command = Command::new("git");
command.args(["ls-remote", "--", &address.url]);
```

Each item arrives exactly as it is. There is nothing to take apart, so a `;` is just
a letter in a strange address.

## 2. An argument can still be a trap

Git has options that run other programs. If an "address" starts with `-`, Git
could read it as an option. We stop this in two places. The address is refused:

```rust
if text.starts_with('-') || text.chars().any(char::is_control) {
    return Err(Error::invalid("That is not a valid address."));
}
```

And every call has `--` before the address. This means "no options after this
point".

Git also knows addresses that start a helper program, such as `ext::command`. Those
are refused too, and Git itself gets a list of what is allowed:

```rust
.env("GIT_ALLOW_PROTOCOL", protocols)
.env("GIT_TERMINAL_PROMPT", "0")
```

The second line forbids Git to ask for a password in the terminal. Nobody would see
the question, and the program would wait forever.

## 3. Secrets do not belong in arguments

On many systems, every user can see the arguments of all running programs. So a
password must never be there. Another way to hand something to a program is its
**environment**, a list of names and values that other users cannot read:

```rust
for (index, (key, value)) in settings.iter().enumerate() {
    command.env(format!("GIT_CONFIG_KEY_{index}"), key);
    command.env(format!("GIT_CONFIG_VALUE_{index}"), value);
}
```

`enumerate` adds a number to each item of an iterator. `(index, (key, value))` takes
the pair and the pair inside it apart in one step.

## 4. A time limit

A server may never answer. This function waits, but not forever:

```rust
fn wait(child: &mut Child, timeout: Duration) -> io::Result<Option<ExitStatus>> {
    let end = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= end {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(20));
    }
}
```

The type of the answer tells three stories: `Err` means that something broke,
`Ok(Some(status))` that Git finished, and `Ok(None)` that the time was up.

A `Duration` knows its unit. You cannot mix up seconds and milliseconds, as you can
with a plain number.

## 5. Code for one system

Windows opens a black window when a program starts another one. The cure exists only
on Windows, and the code for it would not even compile elsewhere. So we mark it:

```rust
fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}
```

`#[cfg(windows)]` includes the block only when we build for Windows. The last line
says "we do not use this on purpose", so the compiler does not warn us.

This is also why our tests run on three systems. A mistake inside such a block is
invisible on the others.

## 6. Errors that help

Git says things like `fatal: could not read Username`. `explain` looks for words it
knows and turns them into a sentence:

```rust
(Code::Git, "The repository does not exist, or you need to sign in to it with Git first.")
```

The original line is added as a detail, because a person who knows Git may want it.
Before that, `hide_logins` removes any password from it.

## Two design choices

**Nothing in a repository can run.** Git can start scripts called hooks. We point
it to an empty folder of hooks. Submodules, which bring in more repositories, are
never fetched.

**Look first, then install.** The files go to a cache folder. You see them, the
safety check reads them, and only then are exactly these files copied into your
library. We do not download again in between, because the second download could be
different.

## See it yourself

- Read `a_password_reaches_git_but_not_its_arguments` in `src/sources/git.rs`.
- Run `cargo test address`. The tests try many bad addresses.

**Next lesson:** [answering the page with a web server](08-async-and-the-web-server.md).
