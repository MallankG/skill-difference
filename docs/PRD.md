# Skill Difference product requirements

This document says what Skill Difference should do and why. It was written before the code and corrected on 26 December 2026 to match what was built. [How far it is](#how-far-it-is) lists what exists, what is missing and what nobody has checked yet.

Skill Difference is a small page that runs on your own computer and manages the skills of 59 AI coding tools in one place. It aims to match [Skills Manager](https://github.com/xingkongliang/skills-manager) on tool coverage and to go further on usage tracking, cleanup and safe deletes. It is open source under the MIT licence.

A **skill** is a folder with a `SKILL.md` file that teaches an AI tool how to do a task. An **agent** here means the AI tool that reads it, such as Claude Code or Codex.

## Problem

Each agent keeps skills in its own folder, so copies pile up and drift apart. It is hard to see which skills you use, which are broken, and which are safe to delete.

## Goals

- See every skill on the computer in one list, whichever agent it belongs to.
- Install or delete a skill in one click, and undo any delete.
- Know which skills get used, and clear out the rest.
- Start with one command that opens a page in your browser.

It is for anyone who uses several AI coding tools. It is also a project for learning Rust, so its code comes with [lessons](../learning/README.md).

## Not in scope

- A hosted web service, user accounts or a mobile version.
- Managing skills on remote machines.
- Writing new skills with AI.

## Compared to Skills Manager

Skills Manager is strong on coverage, syncing and backup, so we match those and add what it lacks. This comparison comes from reading its README and searching its code at [version 1.51.0](https://github.com/xingkongliang/skills-manager/tree/28c9f62effb865aeb22849f6d199db50769eb0c8). We have not run the app, and later versions may differ.

| Area | Skills Manager 1.51.0 | Skill Difference |
| --- | --- | --- |
| Form | Desktop app to install | One command opens a local page |
| Agents | 59, plus custom ones | The same 59, plus custom ones |
| Usage tracking | None found | Run counts and last used, where the agent keeps logs |
| Unused skill cleanup | None found | Suggested list, removed together |
| Context cost | None found | Estimate per skill and per agent |
| Safety check before install | None found | Shows scripts and flags risky commands it knows |
| Delete | Its own warning says permanent | Goes to trash, with undo |
| Claude Code plugin skills | Not scanned by default | Listed, marked as managed by the plugin |
| MCP servers | Declined as out of scope | Managed on the same page, for 13 agents |
| Edit a skill | Open request ([issue list](https://github.com/xingkongliang/skills-manager/issues)) | Built in |
| Install, updates, tags, presets, projects, Git backup | Yes | Yes |

Claude Code also has its own `/skill-doctor` command, which reports each skill's context cost and usage ([docs](https://code.claude.com/docs/en/skills)). Skill Difference does this across agents, with one-click cleanup.

## Baseline: everything Skills Manager does

The aim is to do everything in this section. [How far it is](#how-far-it-is) names the parts that version 0.3.0 leaves out. The list comes from Skills Manager 1.51.0's README, screen text, app commands, command line tool and recent changelog.

### Library and list

- One central library of skills, in a folder you can move.
- Scan agent folders and import skills already there, one at a time or all together.
- Search by name, description or note. Filter by install method, source, tag, untagged or update available, and group by source.
- Tags: add, rename, delete and edit in bulk. Private notes on each skill.
- Skill details: read the documents and files, see its source, version, agents, presets and projects, and open its folder.
- Select many skills to add, remove, tag, update, export or delete.
- Quick search box (Cmd+K or Ctrl+K) for skills, agents, presets, projects and actions.

### Install and update

- Install from a Git repo (public or private), a local folder, or a `.zip` or `.skill` file.
- Preview a repo's skills, then pick and rename the ones you want. Import a whole folder at once, and cancel midway.
- Browse and search skills.sh, with trending and all-time lists.
- Choose agents right after installing, with your last choice remembered.
- Reopen repos you installed from, and hear when they gain new skills.
- Check for updates by hand or on a schedule: hourly, every 6 hours or daily. Apply them automatically if you choose.
- Compare your copy with the source, file by file.
- Pause any update that would remove or overwrite files you changed.
- Change, relink or detach a skill's source, and keep the local copy when the source disappears.

### Agents

- All 59 built-in agents, with installed ones detected and listed first.
- Custom agents with their own name, icon, global folder and project folder.
- Turn agents on or off, change their folders and reorder them.
- One page per agent showing what is really in its folder, plus an overview of all agents.
- Add or remove skills per agent, by link or by copy.
- Show shared folders, and name every agent that would lose a skill.
- Keep copies you edited inside an agent's folder, and never overwrite files we did not create.

### Presets and projects

- Presets are named groups of skills: create, edit, reorder and delete them.
- Add a preset to chosen agents or projects, see how much of it is there, add the rest or remove it.
- Add a project by hand, or scan a folder to find projects.
- See, add, switch on or off and delete a project's skills for each agent.
- Compare project copies with the library, and update in either direction.
- Link any other folder of skills as its own workspace.

### Backup across computers

- Sign in with GitHub to create a private backup repo, or use any Git address.
- Back up automatically after changes, or on demand.
- Keep several computers in sync, merging changes skill by skill.
- For a conflict, choose mine, theirs or both. A snapshot is saved first.
- Browse and restore snapshots, and restore on a new computer.
- Leave out secrets and skills over 100 MB. Store the sign-in key in the system keychain.
- Rename a device, disconnect it or revoke access.

### Command line and agent control

- A command line tool for the library, agents, presets, projects and Git backup, with JSON output for scripts.
- Preview options on commands that change files.
- A `manage-skills` skill, so your AI agents can manage skills for you.

### Settings and support

- Light, dark or system theme, four text sizes and a network proxy.
- Five languages: English, Simplified Chinese, Traditional Chinese, Korean and Spanish.
- Update notices, a "What's new" page, a quick start guide, an activity log and log export.
- macOS, Windows and Linux.

### What changes in a browser page

Skills Manager can sit in the system tray and check for updates in the background. A page cannot do that once it is closed, so scheduled checks and automatic backup use a small background job that you can switch on. The tray icon and window-close settings are dropped on purpose.

## Core features

These four features are the heart of the product, and each goes further than the baseline.

| Feature | Done when |
| --- | --- |
| One list | Every skill in every detected agent folder appears once, with its agents, source and size. Search and filters work. |
| One-click install | A GitHub link, local folder or zip installs to the agents you tick. |
| One-click delete | The page names every agent affected, then moves the skill to trash. Undo restores it exactly. |
| Usage tracking | Each skill shows its run count, last used date and how the count was made. |

## Extras

All 17 extras are in the plan. Eight overlap with the baseline, so nine are new. "Built" means that the code and a screen for it exist in this repository.

| # | Extra | Done when | In baseline? | Stage | Status |
| --- | --- | --- | --- | --- | --- |
| 1 | Duplicate finder | Exact copies and same-name skills with different content are grouped, and you choose which to keep. | New | 1 | Built |
| 2 | Unused skill cleanup | You pick a period, such as 30 days, and remove the unused ones together. Skills without usage data are never called unused. | New | 2 | Built |
| 3 | Health check | Missing descriptions, broken links and unreadable files are flagged with the reason. | New | 1 | Built |
| 4 | Context cost | Each skill shows estimated tokens always loaded and tokens loaded on use. | New | 1 | Built |
| 5 | On/off switch | A skill turns off without being deleted and comes back unchanged. | Yes | 2 | Built |
| 6 | Updates | Git-based skills show when a newer version exists. You see the changes, including local edits at risk, before updating. | Yes | 3 | Built |
| 7 | Version history | Each update or edit of one skill saves the old version, and one click restores it. The baseline restores the whole library. | New | 3 | Built. Keeps the newest 20 versions of a skill |
| 8 | Sync across tools | One skill can be shared with any set of agents, by link or by copy. | Yes | 2 | Built |
| 9 | Per-project skills | You choose which projects get which skills. | Yes | 3 | Built |
| 10 | View and edit | You can edit `SKILL.md` in the page. The baseline only shows it. | New | 3 | Built, for any text file of a skill |
| 11 | Browse and install | You can search skills.sh and install from the results. | Yes | 4 | Built. The lists are read from the web page of skills.sh, which can change |
| 12 | Tags and favorites | You can tag, star and filter skills. | Yes, except stars | 3 | Built |
| 13 | Skill sets | A named group turns on or off together. | Yes | 3 | Built. A set is added to agents or taken away |
| 14 | Safety check before install | Scripts, network calls and risky commands are shown before anything is copied. | New | 2 | Built |
| 15 | Backup and restore | Your setup saves to a private GitHub repo and restores on a new computer. | Yes | 4 | Partly. Works with any Git address, but does not make the repository for you |
| 16 | Usage charts | Trends show by week, project and agent. | New | 5 | Built, for the four agents with readable logs |
| 17 | MCP servers | Connections for supported agents can be viewed, added, removed and switched off, with secrets hidden. | New | 5 | Built, for 13 agents |

Later additions, from using version 0.2.0 on a real computer and from Vercel's [find-skills](https://github.com/vercel-labs/skills) skill:

| # | Extra | Done when | Status |
| --- | --- | --- | --- |
| 18 | Find by need | You say what you want to do. Your own skills that fit come first, then skills.sh with facts that help to choose. | Built, in 0.3.0 |
| 19 | Ideas for a project | Skills are suggested that fit what a project is made with. Only the names of its tools are sent. | Built, in 0.3.0 |
| 20 | New skill | A new skill starts from a template and is added to the agents you choose. | Built, in 0.3.0 |
| 21 | Password check | Passwords and keys in a skill are shown, and are not backed up without a yes. | Built, in 0.3.0. Finds known shapes only |
| 22 | Remove broken links | All links that lead nowhere go in one step, with undo. | Built, in 0.3.0 |
| 23 | Discover | Trending and most installed skills are shown, also sorted by use. | Built, in 0.3.0. Sorted by the words in the names, because skills.sh has no groups. Trending compares the last two weeks with the two before, in the 2,000 most installed skills, because skills.sh stopped its own list |
| 24 | Own folders | You choose where skills are stored, and add folders to look in. | Built, in 0.3.0 |
| 25 | Ask before reading logs | No log is opened before you say yes, and all counts can be deleted. | Built, in 0.3.0 |

## Supported agents

Skills Manager's code defines exactly 59 built-in agents, and Skill Difference knows the same ones. The table comes from its [agent list](https://github.com/xingkongliang/skills-manager/blob/28c9f62effb865aeb22849f6d199db50769eb0c8/src-tauri/src/core/tool_adapters.rs). **These folders have not been checked against each agent's own documentation.** Some may be wrong or out of date. [CONTRIBUTING.md](../CONTRIBUTING.md#report-a-wrong-folder) says how to report one.

Usage tracking works for four agents: Claude Code, OpenCode, Codex and Pi. The other 55 show "No usage data" until someone finds a log we can read.

Ten agents use or also read the shared folder `~/.agents/skills`. Deleting a skill there can affect all ten, so the page names the installed ones first. They are Cline, Warp, Freebuff, Codex, OpenCode, GitHub Copilot, Pi, DeepSeek Harness, GitLab Duo and MiniMax Code.

| # | Agent | Main skills folder (under home) | Project folder, if different |
| --- | --- | --- | --- |
| 1 | Claude Code | `.claude/skills` |  |
| 2 | Codex | `.codex/skills` |  |
| 3 | OpenCode | `.config/opencode/skills` | `.opencode/skills` |
| 4 | Pi | `.pi/agent/skills` | `.pi/skills` |
| 5 | Grok Build (listed as formerly Cursor) | `.cursor/skills` |  |
| 6 | Grok Build CLI | `.grok/skills` |  |
| 7 | GitHub Copilot | `.copilot/skills` |  |
| 8 | Gemini CLI | `.gemini/skills` |  |
| 9 | Antigravity | `.gemini/config/skills` | `.agents/skills` |
| 10 | Windsurf | `.codeium/windsurf/skills` |  |
| 11 | Cline | `.agents/skills` |  |
| 12 | Warp | `.agents/skills` |  |
| 13 | Freebuff | `.agents/skills` |  |
| 14 | Amp | `.config/agents/skills` |  |
| 15 | Replit | `.config/agents/skills` |  |
| 16 | OMP Agent | `.omp/agent/skills` | `.omp/skills` |
| 17 | Kilo Code | `.kilocode/skills` |  |
| 18 | Roo Code | `.roo/skills` |  |
| 19 | Goose | `.config/goose/skills` |  |
| 20 | Droid | `.factory/skills` |  |
| 21 | TRAE IDE | `.trae/skills` |  |
| 22 | TRAE CN | `.trae-cn/skills` | `.trae/skills` |
| 23 | Deep Agents | `.deepagents/agent/skills` |  |
| 24 | Firebender | `.firebender/skills` |  |
| 25 | Kimi Code CLI | `.kimi-code/skills` |  |
| 26 | Augment | `.augment/skills` |  |
| 27 | IBM Bob | `.bob/skills` |  |
| 28 | CodeBuddy | `.codebuddy/skills` |  |
| 29 | Command Code | `.commandcode/skills` |  |
| 30 | Continue | `.continue/skills` |  |
| 31 | Cortex Code | `.snowflake/cortex/skills` |  |
| 32 | Crush | `.config/crush/skills` |  |
| 33 | iFlow CLI | `.iflow/skills` |  |
| 34 | Junie | `.junie/skills` |  |
| 35 | Kiro CLI | `.kiro/skills` |  |
| 36 | Kode | `.kode/skills` |  |
| 37 | MCPJam | `.mcpjam/skills` |  |
| 38 | Mistral Vibe | `.vibe/skills` |  |
| 39 | Mux | `.mux/skills` |  |
| 40 | Neovate | `.neovate/skills` |  |
| 41 | OpenHands | `.openhands/skills` |  |
| 42 | Pochi | `.pochi/skills` |  |
| 43 | Qoder | `.qoder/skills` |  |
| 44 | Qwen Code | `.qwen/skills` |  |
| 45 | Zencoder | `.zencoder/skills` |  |
| 46 | Rovo CLI | `.rovo/skills` | None documented |
| 47 | ZCode | `.zcode/skills` |  |
| 48 | CodeArts Doer | `.codeartsdoer/skills` |  |
| 49 | AdaL | `.adal/skills` |  |
| 50 | DeepSeek Harness | `.dsh/skills` |  |
| 51 | GitLab Duo | `.gitlab/duo/skills` | `.agents/skills` |
| 52 | MiniMax Code | `.minimax/skills` |  |
| 53 | OpenClaw | `.openclaw/skills` |  |
| 54 | Hermes Agent (nested folders) | `.hermes/skills` |  |
| 55 | QClaw | `.qclaw/skills` |  |
| 56 | EasyClaw | `.easyclaw/skills` |  |
| 57 | AutoClaw | `.openclaw-autoclaw/skills` |  |
| 58 | WorkBuddy | `.workbuddy/skills` |  |
| 59 | WorkBuddy AI | `.workbuddy-ai/skills` |  |

## How it works

The command starts a small server on your computer and opens the page in your browser. When you stop the command, the server stops.

- **Agent list:** each agent is one entry in a data file, so adding agent 60 needs no new code.
- **Your files stay put:** skills are found and shown where they already are. Nothing moves until you ask.
- **Sharing:** links are the default, so one edit reaches every agent. Copies are used where an agent is reported to reject links. So far that is Antigravity, in projects and on macOS.
- **On/off:** switching a skill off moves it, and every link to it, to a holding folder. Switching it on puts everything back. This is the same for every agent. The agents' own switches, such as `skillOverrides` in Claude Code, are not used.
- **Usage history:** Claude Code deletes its logs after 30 days unless its settings say otherwise. We save daily counts, so history grows from the first run.

### Backend in Rust

The backend is written in Rust. It compiles to a single program file with the page built in, so people need only that file, plus `git` for repositories and backup.

| Part | Library | Job |
| --- | --- | --- |
| Local server | axum | Answers requests from the page |
| Saved data | rusqlite | Stores tags, history and usage counts in one SQLite file |
| Reading files | serde | Turns settings and logs into Rust data |
| Links and git | Standard library, installed `git` | Shares skills and checks for updates |

The page is written in TypeScript with React. Its buttons, dialogs and menus are shadcn/ui components, and everything it needs, fonts too, is inside the program.

### Learning Rust along the way

Each part of the code teaches a few ideas, and has a lesson in [learning/](../learning/README.md) that explains the real code in plain words.

### How usage is counted

Only after you allow it, because the logs hold your conversations.

| Agent | What we count | Quality |
| --- | --- | --- |
| Claude Code | Skill calls in the logs, plus skills typed as `/name` | Exact |
| OpenCode | Skill calls in its database | Exact |
| Codex, Pi | Times the agent opened the skill's `SKILL.md`, plus skills the person asked for by name | Estimate |
| Other 55 | Nothing yet | Shown as "No usage data" |

"Exact" means the agent writes down each use itself. It does not mean that the count has been compared by hand.

## Safety rules

The page can change files, so other websites must not be able to reach it.

- It accepts connections only from this computer, and every request needs a secret key made at startup.
- Skill contents, usage and logs never leave the computer unless you turn on backup. Backup sends skills, tags, notes and presets, not usage.
- Only skill names, project folders, days and counts are saved from logs, never your conversations.
- Every change to an agent's MCP settings file saves a copy of the old file first.
- Installing a skill never runs its scripts.
- Passing the safety check means "no known risks found", not "safe".

[SECURITY.md](SECURITY.md) explains how each rule is kept, and what is not protected.

## Success measures

These are targets. Only the ones marked "tested" have an automated test.

- The list matches a manual count of skill folders on a real computer exactly. Not checked.
- A skill in the folder of each of the 59 agents is found. Tested, on made-up home folders.
- All 59 agents pass an install, switch off, switch on, delete and undo test. Partly tested: these actions are tested with several agents, not with all 59.
- The page opens in under 2 seconds with 500 skills. Tested with 2,000 skills, against made-up data and not the real program.
- Claude Code counts match a hand check of 20 sessions. Not checked.
- No test loses a file. Tested: most library tests compare every file before and after.

## Build stages

1. **See everything (read-only):** scanner, list, search, skill details, agent pages and usage tracking, plus extras 1, 3 and 4.
2. **Change things safely:** library, install, delete with undo, and add or remove per agent, plus extras 2, 5, 8 and 14.
3. **Organize and update:** presets, tags, notes, projects and updates, plus extras 6, 7, 9, 10, 12 and 13.
4. **Discover, back up and release:** skills.sh, Git backup, background job, agent control, languages and installers, plus extras 11 and 15.
5. **Go further:** extras 16 and 17.

The code for all five stages is part of version 0.1.0.

## How far it is

### Not in version 0.3.0

- Signing in with GitHub to create the backup repository, and revoking another computer's access. Make an empty private repository yourself, then enter its address.
- Storing a sign-in key. The `git` program on your computer signs in, with whatever it already uses.
- A "What's new" page.
- The agents' own on/off switches.

### Not checked yet

- **Agent folders.** The 59 entries come from Skills Manager's list. Nobody has compared them with each agent's own documentation.
- **Real logs.** The log readers are tested with made-up logs in the shape we expect. Agents change their logs without notice.
- **macOS and Windows.** The tests run on both for every change. Version 0.2.0 was tried on one Mac with real skills, only to look at them. Nobody has used it by hand on Windows yet.
- **The background job.** Tests check the files it writes. The real schedulers of macOS, Windows and Linux are not part of the tests.
- **Finding skills.** The tests use made-up answers of skills.sh and GitHub.
- **MCP servers.** The shapes come from each agent's documentation. The tests do not start the agents themselves.
