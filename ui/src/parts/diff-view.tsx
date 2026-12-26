import type { FileChange } from "../api.ts";
import { foldSame, parseUnified, type DiffLine } from "../lib/diff.ts";
import { number } from "../lib/format.ts";
import { t } from "../text/index.ts";
import { Icon } from "./icons.tsx";

const MAX_LINES = 1500;

export function DiffView({ lines }: { lines: DiffLine[] }) {
  return (
    <div class="diff" tabIndex={0} role="region" aria-label={t.diff.label}>
      <table>
        <tbody>
          {lines.slice(0, MAX_LINES).map((line, index) => line.kind === "gap" ? (
            <tr key={index} class="gap"><td colSpan={3}>{line.text ? t.diff.sameLines(Number(line.text)) : "⋯"}</td></tr>
          ) : (
            <tr key={index} class={line.kind}>
              <td class="line-number">{line.left ?? ""}</td>
              <td class="line-number">{line.right ?? ""}</td>
              <td class="line-text">
                <span class="sign" aria-label={line.kind === "same" ? undefined : t.diff[line.kind]}>
                  {line.kind === "add" ? "+" : line.kind === "remove" ? "−" : " "}
                </span>
                {line.text}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {lines.length > MAX_LINES && <p class="muted">{t.diff.tooLong(number(lines.length - MAX_LINES))}</p>}
    </div>
  );
}

export function FileChanges({ changes }: { changes: FileChange[] }) {
  return (
    <div class="changes">
      {changes.map((change) => (
        <details key={change.path} open={changes.length <= 3}>
          <summary>
            <Icon name="next" />
            <span class="path">{change.path}</span> <span class={`tag-kind ${change.kind}`}>{t.diff[change.kind]}</span>
          </summary>
          {change.diff ? <DiffView lines={foldSame(parseUnified(change.diff), 4)} /> : <p class="muted">{t.diff.noText}</p>}
        </details>
      ))}
    </div>
  );
}
