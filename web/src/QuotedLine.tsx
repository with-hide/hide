// A line another program printed (a pane's shell, Git), quoted beside the
// screen's own sentence as that program wrote it: it is not translated, and
// it is the operator's own content, so no log keeps it.

// `boxed` sets it apart from the sentences around it in a light code box, for
// a place where it would otherwise read as one more line of the screen's own.

export function QuotedLine({ line, boxed = false }: { line: string; boxed?: boolean }) {
  return (
    <span className={boxed ? "block break-all rounded-sm bg-code-block px-sm py-xs font-mono text-caption text-subtle-foreground" : "block break-all font-mono text-caption text-muted-foreground"} data-quoted-line="true">
      {line}
    </span>
  );
}
