# Lesson 8: Async and the web server

**What we built:** a small web server on your own computer that shows the page and
does what you click.

**Rust ideas:** `async` and `await`, `Arc`, shared state, and moving slow work to
other threads.

The code in this lesson is simplified. It shows the ideas behind `src/server.rs` and
`src/api.rs`, not the exact lines.

## The big picture

When you click "Delete" on the page, this happens:

1. The browser sends a request to `127.0.0.1`, an address that always means "this
   computer".
2. The server checks that the request comes from our own page.
3. It calls the same library function that the command line uses.
4. The answer goes back as JSON.

The crate `axum` understands web requests, and `tokio` runs the waiting work.

## 1. Async: waiting without blocking

A server waits most of the time: for a request, for the disk, for another server.
With normal functions, a thread that waits cannot do anything else.

An `async` function can pause. While it waits, the thread works on something else:

```rust
// Simplified
async fn serve(app: Arc<App>) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    axum::serve(listener, routes(app)).await
}
```

`.await` marks each place where the function may pause. Calling an `async` function
alone does nothing. It only runs when something awaits it. Tokio is the **runtime**:
it wakes up each function when its answer is there.

The port `0` means "any free port". We bind to `127.0.0.1` and not to `0.0.0.0`,
which would open the server to everyone in your network.

## 2. Arc: many owners

In lesson 3 each value had one owner. But many requests need the same `App` at the
same time, and nobody knows which one ends last.

`Arc` allows several owners. It counts them, and cleans up when the last one is
gone:

```rust
// Simplified
let app = Arc::new(App::open(&home)?);
let for_this_request = Arc::clone(&app);
```

`Arc::clone` does not copy the database. It only adds one to the counter.

`Arc` gives out shared, read-only access. To change something you also need a lock.
That is the `Mutex` around the connection from lesson 4. The two are often used
together: `Arc` for sharing, `Mutex` for taking turns.

Rust checks this with two traits. `Send` means that a value may move to another
thread, and `Sync` means that several threads may look at it. You rarely write
them. If a type is not safe to share, the program does not compile.

## 3. Slow work goes elsewhere

Our library functions are normal functions. Reading a thousand folders blocks the
thread, and then the server could not answer anyone else. So we send such work to
threads that are made for it:

```rust
// Simplified
let answer = tokio::task::spawn_blocking(move || api::call(&app, &name, body)).await;
```

`move` gives the closure its own values. It may run longer than the function that
started it, so it must not borrow from there.

This is a good trade for us. Only the thin outer layer is `async`. Everything else
stays simple, and the command line can use it too.

## 4. One way in

There is one address for each action, such as `/api/skills.delete`. Each has a
request type, and serde from lesson 6 fills it:

```rust
// Simplified
#[derive(Deserialize)]
struct Delete {
    ids: Vec<String>,
    #[serde(default)]
    confirm: Confirm,
}
```

If the JSON does not fit the type, the request is refused before our code runs.

An error goes back as JSON as well, with its `code`. The page looks at that code.
For `needs_confirmation` it opens a dialog, and then sends the same request again
with `confirm`.

## 5. Who may ask?

"Only on this computer" is not enough. Any website that you visit runs code in your
browser, and that code can also send requests to `127.0.0.1`. So the server checks
three things:

- **Host:** the request must name our own address. This stops a website whose name
  suddenly leads to your computer.
- **Origin:** the browser says which site sent the request. It must be our page.
- **Key:** each start makes a new random key. Only our page knows it.

The key is in the address after `#`. Browsers do not send this part to servers, so
it does not end up in a log. [The security model](../docs/SECURITY.md) explains more.

## Two design choices

**The page is inside the program.** The files of the page are built into it with
the same kind of macro as the agent list. There is one file to install, and the page
always fits the program.

**The database is never held while we wait.** A `db()` guard that lives across an
`.await` could stop every other request. Our `async` layer never touches the
database, so this cannot happen.

## See it yourself

- Start `cargo run`, open the developer tools of your browser, and look at the
  requests while you click.
- Copy the address of the page without the part after `#`, and open it in a private
  window. The page opens, but it gets no data.

**Next lesson:** [testing that nothing gets lost](09-testing.md).
