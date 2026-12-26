# Changelog

All important changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the version numbers follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

A version counts as released when it is on the [releases page](https://github.com/MallankG/skill-difference/releases). Until then, its notes can still change.

## [Unreleased]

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

[Unreleased]: https://github.com/MallankG/skill-difference/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/MallankG/skill-difference/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/MallankG/skill-difference/releases/tag/v0.1.0
