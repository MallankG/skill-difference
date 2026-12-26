# shadcn/ui components

These files follow [shadcn/ui](https://ui.shadcn.com) (MIT): the code is ours to change, the behaviour comes from [Radix](https://www.radix-ui.com). Two things differ from the originals:

- Everything that floats is drawn in the element `#layer`, see `layer()` in `../lib/utils.ts`.
- Colours beyond the shadcn set are `success` and `warning`. They are defined in `../css/app.css`.

Our own parts, which know about words, waiting and errors, are in `../parts`.
