# Changelog

All important changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the version numbers follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

A version counts as released when it is on the [releases page](https://github.com/MallankG/skill-difference/releases). Until then, its notes can still change.

## [Unreleased]

### Changed

- A new logo: one S, cut in half, with halves that no longer line up.

## [0.3.0] - 2026-12-30

### Added

- **Find by need.** Say what you want to do, such as "test my React app". Your own skills that fit come first, then the ones of skills.sh with installs, stars, a mark for well-known publishers, and a warning when nobody looks after a skill any more. In the terminal: `find`.
- **Discover.** What is trending on skills.sh and what is installed most, for everything or for one use, such as design, development or marketing. In the terminal: `trending`.
- **Your own folders.** Choose where your skills are stored, and add folders to look in. In the terminal: `folders`.
- **What it reads,** a list in Settings.
- **Ideas for a project.** Skills that fit what the project is made with. In the terminal: `projects ideas`.
- **New skill.** Start your own skill from a template. In the terminal: `new`.
- **A check for passwords.** Passwords and keys inside skills are shown as a problem, and such a skill waits for your yes before it is backed up.
- **Remove all broken links in one step,** with undo. In the terminal: `clean-links`.
- Save the activity list to a file. In the terminal: `activity`.

### Changed

- The "Hot" and "Trending" lists of skills.sh are gone, because the site now sends the same skills in all of them. Discover works out what is trending from the installs of the last weeks.
- **Logs are read only after you say yes.** They hold your conversations, so the page asks first. Until then, uses are not counted. You can switch it off again and delete all counts. In the terminal: `logs allow`, `logs stop` and `logs forget`.
- "Find projects" no longer starts with your whole home folder. You choose where it looks.
- The safety check is faster for large skills and shows at most eight harmless findings of one kind.
- Broken links have their own list and no longer fill the list of skills.
- An agent whose folder holds only an empty skills folder no longer counts as installed.
- Usage says when a name is not in your list, such as a skill that is built into the agent.

### Fixed

- Skills that Claude syncs from your account were missing.
- The start of the usage records was too late, so skills could be called "unknown" too often.
- Uses were also counted for a skill of the same name in another agent.
- `list --json` showed no uses the first time.
- The Agents page said "0 skills" while it was still loading.

## [0.2.0] - 2026-12-26

### Changed

- The page has a new look, built with shadcn/ui components and its neutral colours, in light and dark.
- Menus and lists look the same on every system, and work with the keyboard: arrow keys, first letters and `Esc`.
- The fonts Geist and Geist Mono are part of the program. The page still loads nothing from the internet.

## [0.1.0] - 2026-12-26

The first version.

### Added

- One list of all skills of 59 agents, with a mark that shows how each agent has a skill. You can also add your own agents.
- A library that keeps one original of each skill and links it to the agents you choose.
- Install from a Git repository, a folder, a `.zip` or `.skill` file, or skills.sh, with a preview first.
- A safety check for known risky patterns before each install and update.
- Updates that show each changed line, ask before they replace your edits, and keep up to 20 older versions.
- Delete, remove and switch off with undo, and a trash that is never emptied by itself.
- Usage counts: exact for Claude Code and OpenCode, an estimate for Codex and Pi.
- Lists of unused and doubled skills, and an estimate of the context each skill needs.
- Tags, notes, stars, presets and projects.
- MCP servers of 13 agents, with hidden secrets.
- Backup to your own Git repository, and sync between computers.
- An optional background job for update checks and backups.
- A page in five languages, with light and dark theme and full keyboard use.
- Commands for the terminal, with JSON output.

### Known limits

- The macOS and Windows programs are not signed, so these systems may show a warning.
- The agent folders have not been checked against the documents of each agent.
- Compressed logs of Codex are not read, so its counts can be too low.

[Unreleased]: https://github.com/MallankG/skill-difference/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/MallankG/skill-difference/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/MallankG/skill-difference/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/MallankG/skill-difference/releases/tag/v0.1.0
