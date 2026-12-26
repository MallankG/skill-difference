// Dialogs and messages. Focus stays inside a dialog, and goes back after it.

import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { closeToast, reload, say, sayError, useStore, type Toast } from "../store.ts";
import { t } from "../text/index.ts";
import {
  AlertDialog, AlertDialogContent, AlertDialogTitle, Dialog as DialogRoot, DialogContent, DialogTitle,
} from "../ui/dialog.tsx";
import { Button, Check } from "./basics.tsx";
import { Icon } from "./icons.tsx";

export function Dialog(props: {
  title: string;
  onClose: () => void;
  children?: ReactNode;
  footer?: ReactNode;
  wide?: boolean;
  alert?: boolean;
  onSubmit?: () => unknown;
}) {
  const box = useRef<HTMLDivElement>(null);
  // The element that had the focus before this dialog was drawn.
  const [before] = useState(() => document.activeElement);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // A form in a dialog must not send the form behind it.
    event.stopPropagation();
    void props.onSubmit?.();
  };
  const shared = {
    ref: box,
    className: props.wide ? "sm:max-w-2xl" : "",
    "aria-describedby": undefined,
    onOpenAutoFocus: (event: Event) => {
      event.preventDefault();
      const find = (query: string) => box.current?.querySelector<HTMLElement>(query);
      (find("[data-autofocus]") ??
        find(".dialog-body :is(input, textarea, [role=combobox], [role=checkbox]):not(:disabled)") ??
        find("[data-slot=dialog-footer] button"))?.focus();
    },
    onCloseAutoFocus: (event: Event) => {
      event.preventDefault();
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    },
  };
  const content = (title: ReactNode) => (
    <form className="flex min-h-0 flex-col" onSubmit={submit} noValidate>
      <header className="flex items-start justify-between gap-4 px-6 pt-5 pb-3">
        {title}
        {!props.alert && <Button small kind="quiet" icon="close" className="-mt-1 -mr-2 size-8" label={t.common.close} onClick={props.onClose} />}
      </header>
      <div className="dialog-body">{props.children}</div>
      {props.footer && <footer data-slot="dialog-footer" className="flex flex-wrap justify-end gap-2 border-t px-6 py-4">{props.footer}</footer>}
      {props.onSubmit && <button type="submit" hidden aria-hidden="true" tabIndex={-1} />}
    </form>
  );
  const heading = "text-lg leading-snug font-semibold wrap-anywhere";
  const onOpenChange = (open: boolean) => !open && props.onClose();
  if (props.alert) {
    return (
      <AlertDialog open onOpenChange={onOpenChange}>
        <AlertDialogContent {...shared}>{content(<AlertDialogTitle className={heading}>{props.title}</AlertDialogTitle>)}</AlertDialogContent>
      </AlertDialog>
    );
  }
  return (
    <DialogRoot open onOpenChange={onOpenChange}>
      {/* A click beside a form would throw away what was typed. */}
      <DialogContent {...shared} onInteractOutside={(event) => props.onSubmit && event.preventDefault()}>
        {content(<DialogTitle className={heading}>{props.title}</DialogTitle>)}
      </DialogContent>
    </DialogRoot>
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
        <ul className="details" tabIndex={0}>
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
    <section className="toasts" aria-label={t.common.messages}>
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
      className={`toast ${toast.tone}`}
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(false)}
      onFocusCapture={() => setHeld(true)}
      onBlurCapture={() => setHeld(false)}
    >
      <Icon name={toast.tone === "error" ? "warning" : "check"} />
      <div className="toast-text">
        <p>{toast.text}</p>
        {toast.details && toast.details.length > 0 && (
          <ul className="details">{toast.details.slice(0, 5).map((detail) => <li key={detail}>{detail}</li>)}</ul>
        )}
      </div>
      {toast.undo && <Button small onClick={undo}>{t.common.undo}</Button>}
      <Button small kind="quiet" icon="close" label={t.common.close} onClick={() => closeToast(toast.id)} />
    </div>
  );
}
