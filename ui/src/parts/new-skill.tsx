// Starts a new skill from a template, then opens its file.

import { useState } from "react";
import { call } from "../api.ts";
import { go } from "../router.ts";
import { messageOf, reload, say } from "../store.ts";
import { t } from "../text/index.ts";
import { AgentPicker, usePicked } from "./agent-picker.tsx";
import { Button, TextField } from "./basics.tsx";
import { Dialog } from "./dialog.tsx";

export function NewSkill({ onClose }: { onClose: () => void }) {
  const [name, setName] = useState("");
  const [when, setWhen] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const { picked, setPicked, targets, remember } = usePicked();
  const ready = name.trim() !== "" && when.trim() !== "";
  const save = async () => {
    if (!ready || busy) return;
    setBusy(true);
    setError(null);
    try {
      const { slug } = await call("skills.create", { name, description: when, targets });
      remember();
      await reload("skills", "projects");
      onClose();
      say(t.create.made(slug));
      go("skills", `lib:${slug}`, "files", "SKILL.md");
    } catch (failure) {
      setError(messageOf(failure));
      setBusy(false);
    }
  };
  return (
    <Dialog
      title={t.create.title}
      onClose={onClose}
      onSubmit={save}
      footer={
        <>
          <Button onClick={onClose}>{t.common.cancel}</Button>
          <Button kind="main" disabled={!ready || busy} onClick={save}>{t.create.make}</Button>
        </>
      }
    >
      <p className="muted">{t.create.about}</p>
      <TextField autoFocus required label={t.create.name} hint={t.create.nameHint} value={name} onInput={setName} />
      <TextField required label={t.create.when} hint={t.create.whenHint} placeholder={t.create.whenPlaceholder} value={when} onInput={setWhen} />
      <AgentPicker noMode picked={picked} onChange={setPicked} />
      {error && <p className="error" role="alert">{error}</p>}
    </Dialog>
  );
}
