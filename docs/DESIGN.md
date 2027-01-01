# Design of the page

The page is for work: compare many skills, find the odd one, act, undo. The controls and colours are those of [shadcn/ui](https://ui.shadcn.com). These rules describe what is in `ui/src/ui/`, `ui/src/parts/` and `ui/src/css/app.css`. When you change the code, change this page too.

## The idea: marks

Each row of the skill list has one small square per agent, always in the same order. The eye can run down a column and see where something is missing or different. The square shows how the agent has the skill:

| Mark | Looks like | Means |
| --- | --- | --- |
| `link` | Green fill | Linked, so always the same as the original |
| `copy` | Plain outline | Has its own copy of these files |
| `edited` | Plain outline with an orange corner | Has its own copy, and someone edited it |
| `differs` | Orange, with an orange corner | Has a different version with the same name |
| `plugin` | Grey fill | Comes from a plugin |
| `off` | Dashed outline, letters struck through | Switched off |
| `absent` | A small dot | Does not have it |

Each mark also differs in shape, not only in colour. A screen reader gets a sentence instead of the squares. The two letters come from the agent's name and are never used twice (`ui/src/lib/presence.ts`).

## Colour

The colours are the neutral theme of shadcn/ui: black, white and greys, so that the few colours mean something. Each is a CSS variable at the top of `app.css`, with a value for light and one for dark. To use another shadcn theme, replace these values. Never write a colour anywhere else.

| Variable | Use it for |
| --- | --- |
| `--background`, `--card`, `--popover`, `--sidebar` | The page, cards on it, things that float, the side menu |
| `--foreground`, `--muted-foreground` | Text, and text that matters less |
| `--border`, `--input`, `--ring` | Lines, the edge of controls, the focus |
| `--primary` | The main action |
| `--muted`, `--accent` | Quiet fills, and what the mouse is on |
| `--success` | "This is the same", added lines, updates. Ours, not from shadcn |
| `--warning` | "This is different": problems and edited files. Ours, not from shadcn |
| `--destructive` | Risk, errors, removed lines, and actions that take something away |
| `--chart` | Bars |
| `--logo`, `--logo-top`, `--logo-bottom` | The logo only. The same in light and dark |

Orange does not mean danger. It means "look here, this is not the same".

The class `dark` on the page switches to the dark values. `store.ts` sets it from the setting, or from the system.

## Type and size

- The fonts are Geist and Geist Mono. They are part of the program, so nothing is loaded from the internet. Korean, Chinese and other scripts use the system's font.
- Sizes are in `rem`, so the text size setting scales the whole page. Use `px` only for thin lines and hidden elements.
- Numbers have equal width (`tabular-nums`), so columns line up.
- Paths and code use Geist Mono and may break anywhere, because paths are long.
- Corners come from `--radius`. Cards have a light shadow. Things that float have a stronger one: menus, dialogs, messages and the bar for selected skills.

## Layout

- The side menu is 15 rem wide. Below 56 rem it becomes a drawer.
- A page has a title, then cards (`Section`). A list inside a card reaches its edges (`flush`).
- The skill list and one skill stand side by side when there is room. Otherwise the skill replaces the list, with a way back.
- The skill list measures its own width, not the window's. With less room it first hides the numbers, then puts the marks under the name.
- Nothing scrolls sideways at 360 px, in any language or text size. The browser tests check this.
- Long lists draw only the rows you can see (`virtual.tsx`).

## Controls

The files in `ui/src/ui/` are the shadcn components. The ones in `ui/src/parts/` add words, waiting and errors to them. Screens use the parts.

- **Buttons** (`Button`): one `main` button per place, `plain` for others, `quiet` in toolbars, `danger` for deleting, removing and going on despite a warning. While its work runs, a button cannot be pressed again.
- **Switches** (`Switch`) act at once. **Checkboxes** (`Check`) choose something for a later button.
- **Button text** says what will happen, with the number: "Delete 3 skills", never "OK".
- **Icons** are from Lucide. `icons.tsx` gives them names by what they mean here. An icon without text needs a `label`.

## Asking, telling, undoing

- Do not ask "Are you sure?" for something that can be undone. Do it, and show a message with "Undo".
- Ask only when the action reaches further than it looks: other agents lose the skill, or edited files are affected. Name them in the dialog.
- In a question, "Cancel" has the focus. Focus returns to where it was when a dialog closes.
- An error says what happened and what to do next, in a full sentence.
- An empty screen says why it is empty and offers the next step.

## Words

- All text is in `ui/src/text/`, in five languages: English, Spanish, Korean, Simplified Chinese and Traditional Chinese. TypeScript refuses a language that misses a sentence.
- Short, plain and exact. Sentence case. No exclamation marks.
- Never show an estimate as a fact. Codex and Pi counts have a `~` in front.

## Keyboard

| Key | Does |
| --- | --- |
| `/` | Go to the search field |
| `Cmd+K` or `Ctrl+K` | Go to a skill, screen or action |
| Arrow keys | Move in the list |
| `Space` | Select. With `Shift`, select from the last one to here |
| `Enter` | Open |
| `Cmd+A` or `Ctrl+A` | Select all in the list |
| `Delete` | Move to the trash |
| `Esc` | Close, or clear the selection |

## Access for everyone

- Everything works with the keyboard, and the focus is always visible.
- Dialogs, menus and lists use Radix, which keeps the focus inside and handles the keys.
- Animation stops when the system asks for less motion.
- The marks and bars stay visible in the high contrast mode of Windows.

The page has not been checked by an accessibility specialist or with a full set of screen readers. Reports are welcome.

## Skill text is not trusted

Skill documents are shown as text and simple elements, never as HTML. Images are shown as their description, so opening a skill contacts no other site. Only `http` and `https` addresses become links. Keep it so: see [SECURITY.md](SECURITY.md).
