# Lesson 4: SQLite and transactions

**What we built:** a small database for tags, presets, counts and settings.

**Rust ideas:** `Mutex`, guards, scopes, and reading rows into values.

## The big picture

Files are good for skills, but not for questions such as "how often was each skill
used in the last 30 days?". For that we use **SQLite**, a database that is a
library and not a server. All data is in one file, `data.sqlite`.

- `src/schema.sql` describes the tables.
- `src/app.rs` opens the database.
- Each feature reads and writes its own tables.

You talk to a database in a language called **SQL**. The crate `rusqlite` connects
it with Rust.

## 1. One App for everything

Every feature gets a borrowed `App`:

```rust
pub struct App {
    pub home: PathBuf,
    pub data: PathBuf,
    db: Mutex<Connection>,
}
```

`home` and `data` are `pub`, but `db` is not. Others must ask for the database
with `app.db()`.

## 2. Mutex: one at a time

The page can send several requests at once, and each may run on its own
**thread**. Threads are parts of a program that run at the same time. A database
connection cannot be used by two of them at once.

A `Mutex` is a box with one key. `lock()` waits for the key and gives you a
**guard**, which lets you use what is inside:

```rust
pub fn db(&self) -> MutexGuard<'_, Connection> {
    self.db.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
```

There is no way around the box. Rust does not compile code that shares a
connection between threads without such protection.

You do not give the key back yourself. As in lesson 3, it happens when the guard
goes away. (`poisoned` means that another thread crashed while it had the key.
Our data on the disk is still correct then, so we go on.)

`'_` is a **lifetime**. It says that the guard borrows from the `App`, so it cannot
live longer than the `App`.

## 3. The trap: waiting for yourself

If a function holds the key and calls another function that wants it, the program
waits forever. The compiler does not find this mistake. We avoid it with short
scopes. A **scope** is everything between `{` and `}`:

```rust
let ids: Vec<String> = {
    let db = app.db();
    let mut query =
        db.prepare("SELECT id FROM parked WHERE kind = ?1 ORDER BY at DESC, rowid DESC")?;
    query.query_map([kind.as_str()], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?
};
ids.iter().map(|id| get(app, id)).collect()
```

The guard `db` goes away at the first `}`. After that, `get` can ask for the
database again.

## 4. Never build SQL from text

Look at `?1` in the query above. It is a place for a value. The value travels
separately, so the database never reads it as a command.

If we put the text together ourselves, a skill called `'; DROP TABLE library; --`
could delete a table. This trick is called **SQL injection**, and `?1` makes it
impossible. The macro `params!` does the same for several values of different types.

## 5. Transactions: all or nothing

Counting has two parts: add to the counts, and remember how far each log was read.
What if the program stops between them?

- Counts saved, position not: next time, the same uses are counted twice.
- Position saved, counts not: some uses are lost.

A **transaction** ties the steps together. This is how `src/usage/store.rs` does it:

```rust
// Simplified
let mut db = app.db();
let change = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
for used in &collected.uses {
    change.execute("INSERT INTO usage_daily ...", params![...])?;
}
for log in &collected.logs {
    change.execute("INSERT INTO usage_logs ...", params![...])?;
}
change.commit()?;
```

Nothing counts until `commit`. If a `?` leaves the function earlier, `change` goes
away without `commit`, and SQLite takes everything back. Here `Drop` helps us
again.

`Immediate` asks for the right to write at the start. If another copy of the
program is writing, we wait at the beginning and not in the middle.

## 6. Insert or add

There is one row for each agent, skill, project and day. The first use creates it,
and the next ones add to it. SQL can do both in one step:

```sql
INSERT INTO usage_daily (agent_id, skill, project, day, runs, last_at)
VALUES (?1, ?2, ?3, ?4, 1, ?5)
ON CONFLICT (agent_id, skill, project, day) DO UPDATE
SET runs = runs + 1, last_at = MAX(last_at, excluded.last_at)
```

`excluded` is the row that we wanted to insert.

## Two design choices

**The database is not the truth about files.** You can delete a folder without
telling us. So we look at the disk each time, and the database adds what the disk cannot
know: notes, tags, counts, and where a skill came from.

**A number for the shape of the data.** The file stores `user_version`. If a newer
version of Skill Difference saved your data, an older one stops with a clear
message instead of damaging it.

## See it yourself

- Read `refuses_data_from_a_newer_version` in `src/app.rs`.
- If you have the `sqlite3` program, look inside your own database:
  `sqlite3 ~/.skill-difference/data.sqlite "SELECT * FROM activity LIMIT 5"`.

**Next lesson:** [reading very big files with iterators](05-iterators-and-big-logs.md).
