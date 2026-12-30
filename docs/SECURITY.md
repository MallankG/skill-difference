# Security model

This page says what Skill Difference protects, from whom, how, and where the protection ends. To report a problem in private, see [the security policy](../SECURITY.md).

## What is worth protecting

- **Your files.** Skills, and the settings files of your agents.
- **Your conversations.** Agents keep logs of them, and we read those logs to count.
- **Your secrets.** Keys in MCP settings, and your sign-in to Git.
- **Your computer.** A skill can hold scripts, and an address can make a program run.

## Who could do harm

| Who | What they might try |
| --- | --- |
| A website you visit | Send requests to the page's server on your computer |
| The author of a skill, archive or repository | Run code during the install, write outside the folder, read private files through a link, trick the page with HTML |
| Someone who changes a skill later | Send something bad as an update |
| Us, by mistake | Delete or overwrite something, or save something private |

## How each rule is kept

### Only you can use the server

| Rule | Where |
| --- | --- |
| Listens on `127.0.0.1` only, so other computers cannot connect | `src/server.rs` |
| Every request to the API needs a key that is random for each start | `src/server.rs` |
| The key reaches the page after the `#` in the address. Browsers never send that part to a server. The page takes it out of the address at once and keeps it for that tab only | `src/server.rs`, `ui/src/api.ts` |
| Requests with a foreign `Host` or `Origin` are refused. A `Host` check stops a trick called DNS rebinding, where another website's name suddenly leads to your computer | `src/server.rs` |

### Your files are safe from accidents

| Rule | Where |
| --- | --- |
| Delete and switch-off move files to a holding folder. Deleting for good is a separate step | `src/parked.rs` |
| Nothing is written to a place that is already taken | `refuse_occupied` in `src/files.rs` |
| Files are replaced in one step, so a crash never leaves half a file | `write_file` in `src/files.rs` |
| Work that a crash interrupted is written down first and repaired at the next start | `src/library/unfinished.rs` |
| Two copies of the program cannot change files at the same time | `write_lock` in `src/app.rs` |
| Edited files, and other agents that lose a skill, need your answer first | `ask` in `src/library/remove.rs` |
| An MCP settings file is copied before each change. If another program changed it meanwhile, we stop | `src/mcp.rs` |

### A skill cannot act during an install

| Rule | Where |
| --- | --- |
| Nothing from a skill is ever run | Everywhere |
| Git runs without hooks and submodules, and only `https`, `ssh` and `git` connections are allowed. An address typed as plain `http` is refused | `src/sources/git.rs`, `src/sources/address.rs` |
| Programs are started with a list of arguments, never through a shell. An address cannot start with `-` | `src/sources/address.rs` |
| Links that lead outside a skill are refused | `copy_folder` in `src/files.rs` |
| Archives with links or with paths such as `../x` are refused. So are archives with more than 10,000 files or 200 MB | `src/sources/archive.rs` |
| You install exactly the files that were checked, from our own copy | `src/sources.rs` |
| The page shows skill text as text, never as HTML, and loads no images | `ui/src/lib/markdown.ts` |
| The browser is told to run only our script and to load nothing from other sites. Styles need to come from our file, or carry a random word that is new for each page load | `src/server.rs` |

### It looks only where it has to

| Place | When |
| --- | --- |
| The skill folders of your agents, whether an agent's own folder exists, and Claude Code's list of plugins with the line in its settings that says which are on | Always. An agent you switch off is left out |
| Folders and projects you added | Always |
| Folders that a link in one of these leads to | Always |
| The settings files of agents that hold MCP servers | When you open that page or use `mcp` |
| The logs of Claude Code, Codex, OpenCode and Pi | Only after you say yes. They hold your conversations |
| Files such as `package.json` in a project | When you ask for ideas for it |
| Folders below one you choose | When you press "Find projects". It looks at names only, and leaves out hidden folders |
| `~/.skill-difference/` | Always. It is our own |

`tests/reads.rs` watches on Linux which files the program opens, and fails when it touches a document, a key or a log without a yes.

### Private things stay private

| Rule | Where |
| --- | --- |
| From logs we save the skill's name, the project folder, the day, the count and the time of the last use. A test searches our whole data folder for text from a conversation | `src/usage.rs`, `tests/usage.rs` |
| A name from a log is saved only when it looks like a name | `clean_name` in `src/usage.rs` |
| MCP secrets are replaced by `••••` before they leave the module | `src/mcp/secrets.rs` |
| A password in a Git address is used once. It is not saved, and it is not visible in the list of running programs | `src/sources/git.rs` |
| A skill with something that looks like a password is not backed up until you allow it. The password is never shown or saved whole | `src/secrets.rs`, `src/backup/held.rs` |
| Backup refuses a public repository unless you allow it on purpose | `src/backup/address.rs` |
| On macOS and Linux, only you can open the data folder | `make_private` in `src/app.rs` |

## The network

There are no analytics. Skill Difference connects to these computers:

- **skills.sh**, when you search or open Discover. A search sends its important words. Ideas for a project send the names of known tools, such as "react", found in files like `package.json`. Nothing else from the project is sent
- **the repository's server**, when you install, check for updates, update or back up
- **api.github.com**, when you search, for the stars and the last change of at most six repositories that were found
- **api.github.com**, at most once a day, to see whether there is a newer Skill Difference. This is the only connection you did not ask for. It never installs anything, and it stops when update checks are switched off in Settings
- **the address of your backup repository**, without signing in, to find out whether strangers can read it

If you switch on the background job, it does the checks and backups you chose without asking again.

## The safety check is not a guarantee

Before an install or update, `src/safety.rs` compares the text of a skill with known patterns: a download that is run at once, reading private keys, deleting everything, invisible characters, instructions to hide something from you, and others.

This is only pattern matching:

- Someone who knows the patterns can write the same thing in another way.
- Harmless skills can match.
- Programs that are not text are named but cannot be checked. Only the first megabyte of a file is read, and at most 5,000 files.

An empty result means "nothing known was found". It never means "this is safe". Install skills only from people you trust, and read them first.

## What is not protected

- **What a skill does later.** When an agent uses a skill, it works with your permissions. Skill Difference is not there to stop it.
- **Other programs that run as you.** They can read the same files, and also our data folder.
- **MCP secrets on your disk.** Agents keep them in plain text, and so do we when we have to: in copies of settings files, in servers you removed, and in servers that are off in agents without an off switch. They are in `config-backups/`, `mcp-undo/` and `mcp-off/` inside `~/.skill-difference/`.
- **A password in the proxy setting.** It is stored in plain text in our database.
- **Secrets in an unusual shape.** `src/secrets.rs` knows common keys and passwords. A backup sends along what it does not recognize.
- **Computers with several users.** On Windows, the data folder has the normal permissions of your user folder. On any system, other users may see the page's address with its key for a moment in the list of running programs, when the browser is opened. With `--no-open`, the program starts no browser.
- **The release itself.** The macOS and Windows programs are not signed. The checksums find a damaged download. To see that a file was built from this repository, use the attestation, as the [README](../README.md#check-where-a-download-comes-from) explains.
