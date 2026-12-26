# Security policy

## Report a problem in private

Please do not open a public issue for a security problem.

1. Go to the [Security tab](https://github.com/MallankG/skill-difference/security/advisories) of this repository.
2. Choose "Report a vulnerability".
3. Say what an attacker could do, how to repeat it, and which version and system you used. `skill-difference --version` prints the version.

Only the maintainers can read your report. If the button is missing, open an issue that says only that you want to report a security problem, without details.

This is a small project without a team on call, so there is no promised time for an answer. Please give us a fair chance to fix the problem before you publish it. If you want, the advisory names you as the person who found it.

## Which versions get fixes

Only the newest release. There are no fixes for older ones.

## What counts

[The security model](docs/SECURITY.md) says what we protect and what we do not. These are examples of what we want to hear about:

- A website, or another computer, can use the local server.
- An address, archive, repository or skill can run something or write outside its folder during an install, an update or a backup.
- A secret or text from a conversation is stored, shown or sent where it should not be.
- An action loses or overwrites a file without asking.

The safety check compares text with known patterns, so there will always be ways around it. A new pattern is welcome as a normal issue or pull request.
