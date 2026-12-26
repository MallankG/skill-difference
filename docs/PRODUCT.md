# Product

This page is the short version of [the product requirements](PRD.md): who Skill Difference is for, what it promises, and how to decide about a change.

## Words we use

- **Skill:** a folder with a `SKILL.md` file that teaches an AI tool how to do a task.
- **Agent:** the AI tool that reads skills, such as Claude Code or Codex.
- **Library:** the folder where Skill Difference keeps the original of each skill you gave it.
- **Link:** a small entry on disk that points to another folder. Agents that have a link to a skill always see the original.
- **Adopt:** move a skill that was already on your computer into the library. The page calls this "Move to your library".
- **Preset:** a named set of skills.
- **Trash:** where deleted things wait until you put them back or delete them for good.

Use the same word for the same thing in the page, the commands, the errors and the documents.

## Who it is for

A developer who uses two or more AI coding tools. They collected skills from several places, and now they have copies that differ, skills they forgot, and folders they do not dare to clean up.

## What they come to do

1. **See what is there.** Which skills do I have, and which agent has which?
2. **Clean up.** Which skills are unused, doubled, broken or expensive? Remove them without fear.
3. **Add and share.** Install a skill once and give it to the agents I choose.
4. **Stay up to date.** See what an update changes before it changes anything.
5. **Move to another computer.** Bring my library with me.

## What we promise

- **Nothing moves until you ask.** Skills are listed where they are.
- **Nothing is lost by accident.** Delete and switch-off move files away, and undo puts them back. Your own edits are never replaced without a question.
- **No surprises.** When an action also affects other agents, the page names them first.
- **Honest numbers.** An estimate says that it is an estimate. "No data" is never shown as "unused".
- **Your data stays with you.** No account, no analytics, no server of ours.

## How to decide about a change

Ask these questions in this order. The first "no" ends the discussion.

1. Can it lose a file, or send something away that the person did not ask to send? Then it needs another design.
2. Does it help with one of the five jobs above?
3. Can a person understand it without reading a manual?
4. Is it still true for someone with one agent and five skills, and for someone with ten agents and 2,000 skills?

## What it is not

It does not write skills with AI, it does not run skills, and it does not manage other computers from afar. It is not a store: it searches [skills.sh](https://skills.sh), which other people run.
