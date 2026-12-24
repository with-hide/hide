// How a control answers a finger: it lights the moment it is touched and fades over `--motion-press-fade` once the finger is
// gone. Both the look (the `press` variant, `web/src/index.css`) and the fade are for a coarse pointer alone, so a mouse sees
// what it saw. What has a fill of its own, or is words alone, dims; what has none takes the fill its hover has.

/** The fade every pressable part carries; the look is the part's own `press:` class. */
export const PRESS_FADE = "pointer-coarse:motion-safe:transition-[color,background-color,border-color,opacity] pointer-coarse:motion-safe:duration-[calc(var(--motion-press-fade)*1s)] pointer-coarse:motion-reduce:transition-none press:duration-0";

/** The look of a control with a fill of its own, or of words alone. */
export const PRESS_DIM = "press:opacity-(--opacity-pressed)";

/** The look of a whole row. */
export const PRESS_ROW = "press:bg-accent";
