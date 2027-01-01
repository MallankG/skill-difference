<img src="docs/logo.svg" alt="" width="72" height="72">

# Skill Difference

See, clean up and share the skills of all your AI coding tools on one page. It runs on your own computer, supports 59 tools, and everything you delete can be undone.

![The skill list: one row per skill, with a mark for every AI tool that has it](docs/screenshot.png)

A **skill** is a folder with a `SKILL.md` file that teaches an AI tool how to do a task. An **agent** is the AI tool that reads it, such as Claude Code, Codex or Cursor.

## Why

Each agent keeps skills in its own folder. After some months you have five copies of the same skill, two of them are different, and nobody knows which ones are still used. Deleting one is a risk, because another agent may read the same folder. Skill Difference shows all of it in one list, says who would be affected, and lets you take back what you did.

## Install

You also need [Git](https://git-scm.com) to install skills from a repository, to update them and to back them up.

### macOS and Linux

```sh
curl -fsSL https://raw.githubusercontent.com/MallankG/skill-difference/main/scripts/install.sh | sh
```

The [script](scripts/install.sh) downloads the newest release, checks its SHA-256 checksum and puts the program in `~/.local/bin`. It never uses `sudo`. If that folder is not on your `PATH`, the script tells you what to do.

### Windows

In PowerShell:

```powershell
irm https://raw.githubusercontent.com/MallankG/skill-difference/main/scripts/install.ps1 | iex
```

The [script](scripts/install.ps1) does the same and uses `%LOCALAPPDATA%\Programs\skill-difference`.

Both scripts read two settings from the environment: `VERSION` for a certain version, such as `0.1.0`, and `INSTALL_DIR` for another folder.

### By hand

1. Download the archive for your system from the [releases page](https://github.com/MallankG/skill-difference/releases).
2. Unpack it.
3. Move `skill-difference` to a folder that is on your `PATH`.

| System | Archive |
| --- | --- |
| Mac with Apple chip | `skill-difference-aarch64-apple-darwin.tar.gz` |
| Mac with Intel chip | `skill-difference-x86_64-apple-darwin.tar.gz` |
| Linux on Intel or AMD | `skill-difference-x86_64-unknown-linux-musl.tar.gz` |
| Linux on ARM | `skill-difference-aarch64-unknown-linux-musl.tar.gz` |
| Windows on Intel or AMD | `skill-difference-x86_64-pc-windows-msvc.zip` |

### With Rust

This needs a current [Rust](https://rustup.rs) and a C compiler, because it builds SQLite.

```sh
cargo install --git https://github.com/MallankG/skill-difference
```

### Warnings on macOS and Windows

The macOS and Windows programs are not signed, because a signing certificate costs money. Your system may warn you when you downloaded the program with a browser. We have not tried every version of these systems, so the words can differ.

- **macOS** says that Apple could not verify the program. Open System Settings, then Privacy & Security, and choose "Open Anyway". Or remove the mark that the browser added: `xattr -d com.apple.quarantine ./skill-difference`. Files that the install script downloads normally do not get this mark.
- **Windows** says "Windows protected your PC". Choose "More info", then "Run anyway".

Do this only for a file from this repository. If you do not want to trust a finished program, build it yourself with the Rust command above.

### Check where a download comes from

Each release has a file `SHA256SUMS`. It shows whether a download is damaged. To see that GitHub built the file from this repository, use the [GitHub command line tool](https://cli.github.com):

```sh
gh attestation verify skill-difference-aarch64-apple-darwin.tar.gz --repo MallankG/skill-difference
```

## Quick start

```sh
skill-difference
```

This starts a small server that only your computer can reach, and opens the page in your browser. Press `Ctrl+C` in the terminal to stop it.

1. **Look around.** All skills are in the list. Nothing was moved or changed.
2. **Open "Clean up"** to see skills that are unused, doubled or broken.
3. **Find a skill:** open "Install" and say what you need, such as "test my React app".
4. **Install a skill:** give it a GitHub address, a folder or a `.zip` file. Read what is inside, choose the agents, and confirm.

## What it does

- **One list of all skills,** with a mark for each agent: linked, own copy, different version, from a plugin, or switched off.
- **Install once, use everywhere.** The original is in your library and the agents get a link to it. Where links do not work, they get a copy.
- **See what is trending** on [skills.sh](https://skills.sh), for everything or for one use: development, design, marketing, writing, data and more.
- **Find a skill by need.** Say what you want to do. The skills you already have come first, then the ones of skills.sh with facts that help you choose: installs, stars, who publishes it, and whether somebody still looks after it. A project can also get ideas that fit what it is made with.
- **Use your own folders.** Choose where your skills are stored, and add folders to look in.
- **Write your own** from a short template.
- **Updates you can read.** See each changed line first. An update that would replace your own edits asks before it does.
- **Usage counts,** if you allow it. They are exact for Claude Code and OpenCode, and an estimate for Codex and Pi. Other agents keep no log that we can read.
- **Clean up** unused and doubled skills and broken links, and see about how much of the agent's memory each skill takes.
- **A safety check** before each install shows scripts and risky commands. It looks for known patterns, so it is a help and [not a guarantee](docs/SECURITY.md#the-safety-check-is-not-a-guarantee).
- **A check for passwords** in your skills. A skill with one is not backed up until you say so.
- **Presets, tags, notes and projects** to keep order.
- **MCP servers** of 13 agents on the same page. MCP is a way to give an agent more tools.
- **Backup** to your own private Git repository, also to share your library between computers.

[The product requirements](docs/PRD.md#how-far-it-is) say what is finished, what is missing, and what is untested.

## Supported agents

59 agents, among them Claude Code, Codex, Cursor, Gemini CLI, GitHub Copilot, OpenCode and Windsurf. See [the full list with their folders](docs/PRD.md#supported-agents). You can add your own on the Agents page.

The folders come from [Skills Manager](https://github.com/xingkongliang/skills-manager). We have not checked each one against the agent's own documents. If one is wrong, you can change it on the Agents page, and [please tell us](CONTRIBUTING.md#report-a-wrong-folder).

## What stays private

- There is no account, no tracking and no server of ours.
- The page can only be opened on your computer, and only with a key that is new at each start.
- It looks only in the skill folders of your agents, in the folders and projects you add, and in its own data folder. It never searches the rest of your computer. Settings shows the whole list.
- Counting uses is off until you allow it, because it needs the logs of your agents, and they hold your conversations. If you say yes, it saves the skill's name, the project folder, the day and the count. It never saves text from a conversation.
- Keys in MCP settings are shown as `••••`.
- A search sends its important words to skills.sh. Ideas for a project send the names of the tools it uses, never your files. For the best results, GitHub is asked for stars and the last change.
- The network is also used to talk to the Git repositories you install from or back up to. The background job does this on a schedule, but only after you switch it on.
- Once a day the program asks GitHub whether there is a newer version. It never installs one by itself. Set "Check for updates" to "Never" in Settings to stop this.

[The security model](docs/SECURITY.md) has the details, and also says what is not protected.

## How deleting and undo work

Deleting moves the skill out of the way, with all its links and copies, and remembers where each one was. "Undo", or "Put back" in the trash, returns everything to its old place. The trash is never emptied by itself: only "Delete for good" removes files.

If another agent reads the same folder, or if you edited a copy, the program names it and asks first. Switching a skill off works in the same way, but the skill stays in the list.

Skills that belong to a plugin are managed by that plugin. You can see them, but not change them here.

Your data is in `~/.skill-difference/`: the library, the trash, older versions and a small database. **If you delete that folder, links to skills in your library stop working.**

## Command line

Everything important also works in the terminal. Add `--json` to use the answer in a script.

```sh
skill-difference list              # all skills, and who has them
skill-difference trending design
skill-difference find "test my React app"
skill-difference install owner/repo
skill-difference new my-skill -d "Use when ..."
skill-difference folders add ~/my-skills
skill-difference logs allow        # count uses from the logs of your agents
skill-difference unused
skill-difference clean-links       # remove links that lead nowhere
skill-difference --help            # all commands
skill-difference install --help    # one command
```

`skill-difference agent-skill install` gives your agents a skill of their own, so that they can use these commands for you.

To start the page without a browser, use `--no-open`. To choose the port, use `--port`.

## What I learned

This project is also a way to learn Rust. These ideas shaped the code:

- **Make the safe way the only way.** There is one function that moves files away, and "delete" uses it. No other part has to remember to be careful.
- **Write down the plan before you act.** A crash can come between any two lines. A short note on disk makes the work repairable.
- **Let the compiler remember.** When a new kind of problem is added, Rust lists every place that does not handle it yet.
- **Say what you do not know.** "No log" and "never used" are different answers, and mixing them up would make people delete skills they need.

[Nine short lessons](learning/README.md) explain the code step by step, for readers who are new to Rust.

## Development

```sh
git clone https://github.com/MallankG/skill-difference
cd skill-difference
cargo test
cargo run
```

The page is written in TypeScript with React and [shadcn/ui](https://ui.shadcn.com) components. Its finished files are in the repository, so you need Node only to change it. See [how to contribute](CONTRIBUTING.md), [the architecture](docs/ARCHITECTURE.md), [the design rules](docs/DESIGN.md) and [the product idea](docs/PRODUCT.md).

## Licence

[MIT](LICENSE). The list of agent folders comes from Skills Manager by Tianliang Zhang, also MIT. See [the credits](THIRD_PARTY.md).
