// A box edits by replacing its draft (words and chips together). The same spelling typed later is a new edit.
// File ids survive staging again, and replacing a file of the same name gives it a new id.
export type SentParts<D> = { readonly draft: D; readonly files: readonly string[] };

export function sameParts<D>(sent: SentParts<D>, draft: D, ids: readonly string[]): boolean {
  return sent.draft === draft && sent.files.length === ids.length && sent.files.every((id, index) => id === ids[index]);
}

/** Intersect the press with the live box once its answer arrives. Each part leaves independently. */
export function takenParts<D>(sent: SentParts<D>, draft: D, files: readonly { id: string }[]) {
  return { draft: sent.draft === draft, files: sent.files.filter((id) => files.some((file) => file.id === id)) };
}
