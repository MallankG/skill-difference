// Decides what the one install field was given.

export type Entered = "empty" | "path" | "archive" | "git" | "search";

export function detect(text: string): Entered {
  const value = text.trim();
  if (value === "") return "empty";
  const isPath = /^(?:~?[/\\]|\.{1,2}[/\\]|~$|[a-z]:[/\\]|file:\/\/)/i.test(value);
  if (isPath || /^[^\s:]+\.(?:zip|skill|tgz|tar\.gz)$/i.test(value)) {
    return /\.(?:zip|skill|tgz|tar\.gz)$/i.test(value) ? "archive" : "path";
  }
  if (/^(?:https?|ssh|git):\/\/\S+$/i.test(value) || /^[\w.-]+@[\w.-]+:\S+$/.test(value)) return "git";
  if (/^(?:github\.com|gitlab\.com|bitbucket\.org|skills\.sh)\/\S+$/i.test(value)) return "git";
  // owner/repo, owner/repo/skill, owner/repo@skill
  if (/^[\w.-]+\/[\w.-]+(?:[/@#][\w./@-]+)?$/.test(value)) return "git";
  return "search";
}
