# How to contribute

Thank you for helping. Small fixes can go straight into a pull request. For something bigger, please open an issue first, so that you do not work for nothing.

Security problems go to [a private report](SECURITY.md), not into an issue. In all places, the [code of conduct](CODE_OF_CONDUCT.md) applies.

## Set up

You need:

- The current stable [Rust](https://rustup.rs), with `rustfmt` and `clippy`
- A C compiler, because SQLite is built from its source
- Git
- Node 22.18 or newer, only when you change the page

```sh
git clone https://github.com/MallankG/skill-difference
cd skill-difference
cargo run
```

`cargo run` uses your real skills. To try things without risk, use a pretend home folder:

```sh
mkdir -p /tmp/home/.claude/skills
cargo run -- --home /tmp/home
```

The tests always use temporary folders.

## Check your change

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

If you changed the page, also run this in `ui/`:

```sh
npm ci
npm run check    # types
npm test
npm run build    # writes ui/dist, which belongs in your commit
npm run e2e      # needs Chrome. Set CHROME to its path if it is not found
```

`npm run mock` shows the page with made-up data, without the Rust program.

GitHub runs the same checks on Linux, macOS and Windows for each pull request.

## Rules for code

Read [the architecture](docs/ARCHITECTURE.md) first. Its ten rules keep people's files safe, and a change that breaks one of them cannot be merged. For the page, read [the design rules](docs/DESIGN.md).

- A fix for a bug comes with a test that fails without it.
- Do not add a dependency for something that a few lines can do.
- Write errors, comments and documents in short, full sentences with easy words.
- If the page or a document describes what you changed, change that too.
- If a [lesson](learning/README.md) quotes a line you changed, update the quote.

## Add agent number 60

An agent is one line in `data/agents.json`:

```json
{"id": "new-agent", "name": "New Agent", "skills_dir": ".new-agent/skills", "project_dir": ".new-agent/skills", "detect": [".new-agent"]}
```

| Field | Meaning |
| --- | --- |
| `id` | Small letters, digits and `-`. Never change it later, because saved data uses it |
| `name` | What people see |
| `skills_dir` | The agent's own skills folder, seen from the home folder |
| `project_dir` | The same inside a project, or `null` if there is none |
| `detect` | The agent counts as installed when one of these exists in the home folder |
| `also_reads` | Optional. Other folders it reads, such as `.agents/skills` |
| `nested` | Optional. `true` when it looks for skills in folders inside folders |

Then:

1. Change the number in two tests: `has_59_agents_with_unique_ids` in `src/agents.rs` and `finds_a_skill_for_each_of_the_59_agents` in `tests/scan.rs`.
2. Add the agent to the table in [the product requirements](docs/PRD.md#supported-agents), and change the number 59 there and in the README.
3. Run `cargo test`.
4. In the pull request, link to the page of the agent's own documentation that names the folder. If there is none, say how you found out.

## Report a wrong folder

The folders have not all been checked against each agent's own documents, so some may be wrong. To help yourself at once, open the Agents page and change the folder there.

Then please open an issue with the form "Wrong agent folder". The most useful part is a link to the agent's own documentation, or its version and what you saw on your computer.

## Releases

This is for maintainers.

1. Set the version in `Cargo.toml` and run `cargo check`, which updates `Cargo.lock`.
2. In `CHANGELOG.md`, move the notes from "Unreleased" to a heading such as `## [0.2.0] - 2027-01-31`. These notes become the text of the release.
3. Merge this, then create and push the tag: `git tag v0.2.0 && git push origin v0.2.0`. Making the tag on the releases page works too. To practise first, start the "Release" workflow by hand: it builds everything and publishes nothing.

GitHub then runs all checks, builds the programs and publishes the release. If one build fails, nothing is published.
