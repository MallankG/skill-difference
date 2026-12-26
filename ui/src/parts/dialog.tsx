// Dialogs and messages. Focus stays inside a dialog, and goes back after it.

import type { ComponentChildren } from "preact";
import { useEffect, useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import { closeToast, reload, say, sayError, useStore, type Toast } from "../store.ts";
import { t } from "../text/index.ts";
import { Button, Check } from "./basics.tsx";
import { Icon } from "./icons.tsx";

export function Dialog(props: {
  title: string;
  onClose: () => void;
  children?: ComponentChildren;
  footer?: ComponentChildren;
  wide?: boolean;
  alert?: boolean;
  onSubmit?: () => unknown;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const title = useId();
  useLayoutEffect(() => {
    const dialog = ref.current!;
    const before = document.activeElement;
    // The browser keeps focus inside a modal dialog and blocks the page behind.
    dialog.showModal();
    const first = dialog.querySelector<HTMLElement>("[data-autofocus]") ??
      dialog.querySelector<HTMLElement>(".dialog-body input, .dialog-body textarea, .dialog-body select") ??
      dialog.querySelector<HTMLElement>("footer button");
    first?.focus();
    return () => {
      dialog.close();
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    };
  }, []);
  const submit = (event: Event) => {
    event.preventDefault();
    void props.onSubmit?.();
  };
  return (
    <dialog
      ref={ref}
      class={`dialog${props.wide ? " wide" : ""}`}
      role={props.alert ? "alertdialog" : undefined}
      aria-labelledby={title}
      onCancel={(event) => {
        event.preventDefault();
        props.onClose();
      }}
      onMouseDown={(event) => {
        if (event.target === ref.current && !props.onSubmit) props.onClose();
      }}
    >
      <form onSubmit={submit} noValidate>
        <header>
          <h2 id={title}>{props.title}</h2>
          <Button kind="quiet" icon="close" label={t.common.close} onClick={props.onClose} />
        </header>
        <div class="dialog-body">{props.children}</div>
        {props.footer && <footer>{props.footer}</footer>}
        {props.onSubmit && <button type="submit" hidden aria-hidden="true" tabIndex={-1} />}
      </form>
    </dialog>
  );
}

const SHOWN_DETAILS = 50;

export function QuestionDialog() {
  const question = useStore((state) => state.question);
  if (!question) return null;
  return <Asking key={question.title + question.text + question.action} question={question} />;
}

function Asking({ question }: { question: NonNullable<ReturnType<typeof useQuestion>> }) {
  const [agreed, setAgreed] = useState(!question.agree);
  const details = question.details ?? [];
  return (
    <Dialog
      alert
      title={question.title}
      onClose={() => question.answer(false)}
      footer={
        <>
          <Button data-autofocus onClick={() => question.answer(false)}>{t.common.cancel}</Button>
          <Button kind={question.danger ? "danger" : "main"} disabled={!agreed} onClick={() => question.answer(true)}>
            {question.action}
          </Button>
        </>
      }
    >
      {question.text && <p>{question.text}</p>}
      {details.length > 0 && (
        <ul class="details" tabIndex={0}>
          {details.slice(0, SHOWN_DETAILS).map((detail) => <li key={detail}>{detail}</li>)}
          {details.length > SHOWN_DETAILS && <li>{t.common.andMore(details.length - SHOWN_DETAILS)}</li>}
        </ul>
      )}
      {question.agree && <Check on={agreed} label={question.agree} onChange={setAgreed} />}
    </Dialog>
  );
}

function useQuestion() {
  return useStore((state) => state.question);
}

export function Toasts() {
  const toasts = useStore((state) => state.toasts);
  return (
    <section class="toasts" aria-label={t.common.messages}>
      <div aria-live="polite" aria-atomic="false">
        {toasts.map((toast) => <ToastView key={toast.id} toast={toast} />)}
      </div>
    </section>
  );
}

function ToastView({ toast }: { toast: Toast }) {
  const [held, setHeld] = useState(false);
  useEffect(() => {
    // Errors stay until they are closed.
    if (held || toast.tone === "error") return;
    const timer = setTimeout(() => closeToast(toast.id), toast.undo ? 12_000 : 5_000);
    return () => clearTimeout(timer);
  }, [held]);
  const undo = async () => {
    try {
      await toast.undo!();
      closeToast(toast.id);
      say(t.common.undone);
    } catch (error) {
      sayError(error);
    }
    await reload("skills", "presets", "projects", "agents", "unused");
    document.dispatchEvent(new Event("skill-difference-changed"));
  };
  return (
    <div
      class={`toast ${toast.tone}`}
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(false)}
      onFocusCapture={() => setHeld(true)}
      onBlurCapture={() => setHeld(false)}
    >
      <Icon name={toast.tone === "error" ? "warning" : "check"} />
      <div class="toast-text">
        <p>{toast.text}</p>
        {toast.details && toast.details.length > 0 && (
          <ul class="details">{toast.details.slice(0, 5).map((detail) => <li key={detail}>{detail}</li>)}</ul>
        )}
      </div>
      {toast.undo && <Button small onClick={undo}>{t.common.undo}</Button>}
      <Button small kind="quiet" icon="close" label={t.common.close} onClick={() => closeToast(toast.id)} />
    </div>
  );
}
