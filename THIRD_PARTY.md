# Credits and other people's work

Skill Difference is under the [MIT licence](LICENSE). It contains work by others, under their own licences.

## Skills Manager

The list of agents and their folders in `data/agents.json` comes from [Skills Manager](https://github.com/xingkongliang/skills-manager) by Tianliang Zhang: the file `src-tauri/src/core/tool_adapters.rs` at commit `28c9f62effb865aeb22849f6d199db50769eb0c8`. Skills Manager was also the model for what Skill Difference should be able to do.

```text
MIT License

Copyright (c) 2026 Tianliang Zhang

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## The page

The page contains these projects. The full licence texts of all its packages are in [ui/dist/LICENSES.txt](ui/dist/LICENSES.txt).

| Project | What it does here | Licence |
| --- | --- | --- |
| [shadcn/ui](https://ui.shadcn.com) | The look and the colours. The components in `ui/src/ui` follow it | MIT |
| [Radix](https://www.radix-ui.com) | The behaviour of dialogs, menus, lists and switches | MIT |
| [React](https://react.dev) | Draws the page | MIT |
| [Tailwind CSS](https://tailwindcss.com), tw-animate-css, tailwind-merge | Styles | MIT |
| [Lucide](https://lucide.dev) | Icons | ISC |
| [cmdk](https://cmdk.paco.me) | The field to go to any skill or screen | MIT |
| clsx, class-variance-authority | Class names | MIT, Apache-2.0 |
| [Geist and Geist Mono](https://vercel.com/font) by Vercel | Fonts | OFL-1.1 |

## Rust libraries

The program contains these libraries, and the libraries that they use in turn.

| Library | What it does here | Licence |
| --- | --- | --- |
| axum | The local web server | MIT |
| tokio | Runs the server's waiting work | MIT |
| clap | Commands and options | MIT or Apache-2.0 |
| rusqlite | Access to the database. Brings SQLite, which is in the public domain | MIT |
| serde, serde_json | Reading and writing JSON | MIT or Apache-2.0 |
| serde_yaml_ng | Reading the header of a skill | MIT |
| toml_edit | Changing TOML settings without losing comments | MIT or Apache-2.0 |
| ureq | Web requests | MIT or Apache-2.0 |
| zip | Reading archives | MIT |
| regex | The patterns of the safety check | MIT or Apache-2.0 |
| sha2 | Fingerprints of files | MIT or Apache-2.0 |
| similar | Showing what changed in a text | Apache-2.0 |
| tempfile, time, getrandom | Temporary files, dates, random numbers | MIT or Apache-2.0 |
| junction | Folder links on Windows | MIT |

Together these are about 200 libraries. All have licences that allow this use, mostly MIT or Apache-2.0. A few use ISC, BSD, Zlib, Unicode-3.0 or CDLA-Permissive-2.0.

Each release archive contains the file `THIRD_PARTY_LICENSES.txt` with the full texts. To make it yourself, run this in the repository:

```sh
python3 scripts/third_party_licenses.py > THIRD_PARTY_LICENSES.txt
```
