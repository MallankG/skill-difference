import { AlertDialog as AlertPrimitive, Dialog as Primitive } from "radix-ui";
import type { ComponentProps } from "react";
import { cn, layer } from "../lib/utils.ts";

const OVERLAY = "fixed inset-0 z-50 bg-black/50 data-[state=open]:animate-in data-[state=open]:fade-in-0";
const CONTENT = "fixed top-[50%] left-[50%] z-50 flex max-h-[calc(100dvh-2rem)] w-full max-w-[calc(100%-2rem)] translate-x-[-50%] translate-y-[-50%] flex-col rounded-lg border bg-background shadow-lg duration-200 outline-none data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=open]:zoom-in-95 sm:max-w-lg";

export const Dialog = Primitive.Root;
export const DialogTitle = Primitive.Title;
export const DialogDescription = Primitive.Description;

export function DialogContent({ className, onInteractOutside, ...props }: ComponentProps<typeof Primitive.Content>) {
  return (
    <Primitive.Portal container={layer()}>
      <Primitive.Overlay data-slot="dialog-overlay" className={OVERLAY} />
      <Primitive.Content
        data-slot="dialog-content"
        className={cn(CONTENT, className)}
        onInteractOutside={(event) => {
          // A message in the corner can be closed without closing the dialog.
          if ((event.target as Element).closest(".toasts")) event.preventDefault();
          else onInteractOutside?.(event);
        }}
        {...props}
      />
    </Primitive.Portal>
  );
}

/** For questions: a click beside it does not close it. */
export const AlertDialog = AlertPrimitive.Root;
export const AlertDialogTitle = AlertPrimitive.Title;

export function AlertDialogContent({ className, ...props }: ComponentProps<typeof AlertPrimitive.Content>) {
  return (
    <AlertPrimitive.Portal container={layer()}>
      <AlertPrimitive.Overlay data-slot="dialog-overlay" className={OVERLAY} />
      <AlertPrimitive.Content data-slot="dialog-content" className={cn(CONTENT, className)} {...props} />
    </AlertPrimitive.Portal>
  );
}

/** A dialog at the left edge. It holds the menu in small windows. */
export function SheetContent({ className, ...props }: ComponentProps<typeof Primitive.Content>) {
  return (
    <Primitive.Portal container={layer()}>
      <Primitive.Overlay data-slot="sheet-overlay" className={OVERLAY} />
      <Primitive.Content
        data-slot="sheet-content"
        className={cn("fixed inset-y-0 left-0 z-50 flex h-full w-72 max-w-[85vw] flex-col border-r bg-sidebar text-sidebar-foreground shadow-lg outline-none data-[state=open]:animate-in data-[state=open]:slide-in-from-left", className)}
        {...props}
      />
    </Primitive.Portal>
  );
}
