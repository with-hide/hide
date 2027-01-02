//! Where each agent draws its composer and what an empty one looks like, and
//! the one parser that judges a styled screen against that declaration
//! (`docs/delivery.md`, Reading the composer).
//!
//! "Empty" is only ever a positive signature: nothing at all, or the agent's
//! known placeholder in its known style. Anything else, including text the
//! declaration cannot place, is content or not found, so a misread screen
//! holds a letter rather than ringing over the operator's words.

use unicode_width::UnicodeWidthChar;

/// The narrowest pane, in columns, in which every declared composer reads
/// both empty and holding text, measured for each agent at this width
/// (`tests/fixtures/composer/*-18-columns-*`); under 27 Codex cuts its
/// placeholder, which its declaration reads as cut ([`Placeholder::cut`]).
/// Hide never draws, sizes or splits a terminal pane under it
/// (`docs/UI_BEHAVIOR.md`, The pane floor).
pub const PANE_FLOOR_COLUMNS: u16 = 18;

/// How an agent's composer sits on the screen and what it may show when it
/// holds nothing of the operator's.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Composer {
    pub region: Region,
    /// What the composer's first line begins with, after its border and
    /// indentation: the first of these it begins with, since an agent may
    /// draw another glyph on another terminal. A glyph stands alone, with a
    /// blank or nothing after it, so omp's `╰─` is not the bottom border of a
    /// dialog. A region whose first line
    /// begins with none of them is not the composer; an empty one, last,
    /// takes a composer with no glyph, and none declared means the region
    /// alone places it.
    pub marker: &'static [&'static str],
    /// The rows that show anything the agent draws under its composer while
    /// nothing is open there, each by the words it begins with while the
    /// composer is empty, such as Antigravity's status line `? for
    /// shortcuts`. A picker, a list, a question or a notice drawn under the
    /// composer may take the keys typed while it is open, so an empty
    /// composer reads empty only above exactly these rows; a composer that
    /// holds text may change their words (agy drops `? for shortcuts`), so
    /// it only has no more rows there. `None` where what lies under it was
    /// not measured, and is not read.
    pub under: Option<&'static [&'static str]>,
    /// What may stand in an empty composer besides spaces. Every line that
    /// is not blank must be one of these for the composer to read empty.
    pub empty: &'static [Placeholder],
    /// Whether the program draws one of `empty` in its empty composer and
    /// nothing under it. Such a composer with no line of `empty` in it holds
    /// blanks the person typed, and one with a row under it has a list or a
    /// question open there: neither reads empty, and what it holds is read
    /// all the same.
    pub empty_is_drawn: bool,
    /// The one mark the agent draws in place of a paste of many lines, when
    /// it draws one with the paste's line count; `None` for an agent that
    /// shows the pasted text itself (Codex) or a mark with no count (omp).
    pub pasted: Option<PasteMark>,
    /// The agent may draw its guess at the next prompt in an empty composer
    /// in a pen typed text can take too, as omp 19 does, so no read can
    /// tell that guess from a draft: text this composer holds has no author
    /// Hide can name ([`Input::Unknown`]).
    pub unmarked_suggestion: bool,
    /// The read of this composer may let out a letter held on a possible
    /// draft and answer what a key left in it: the agent's pickers and lists
    /// were seen not to read as its empty prompt. An agent whose were not
    /// keeps such a letter until its next prompt or Deliver now
    /// (`docs/delivery/bell-and-composer.md`, Catching an agent's screen
    /// change).
    pub pickers_measured: bool,
    /// The other form a program of the agent's family draws its composer
    /// in, read only where this one's region is not on the screen: Pi's
    /// rules bound no composer of a program that draws a box for it. What a
    /// read then says of the text, its placeholder and its paste mark is by
    /// that form's declaration.
    pub other: Option<&'static Composer>,
}

/// The mark an agent draws in its composer for a paste it keeps as one
/// unit, such as Claude Code's `[Pasted text #1 +11 lines]`, which stands
/// for the paste until it is submitted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PasteMark {
    /// The mark's words, with `{n}` for the paste's own number, any digits,
    /// and `{count}` for its size in [`PasteMark::count`]'s unit.
    pub words: &'static str,
    pub count: LineCount,
}

/// How an agent counts the lines of a paste in its mark.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineCount {
    /// The lines of text, a last line break ending the last line rather
    /// than starting another (Pi, Grok, Antigravity).
    Lines,
    /// The line breaks (Claude Code).
    Breaks,
    /// The parts the line breaks divide the paste into, a last line break
    /// starting another (Gajae-Code).
    Parts,
}

impl LineCount {
    fn of(self, text: &str) -> usize {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        match self {
            Self::Lines => text.lines().count(),
            Self::Breaks => text.matches('\n').count(),
            Self::Parts => text.split('\n').count(),
        }
    }
}

impl PasteMark {
    /// Whether `shown` is this mark for a paste of `text`.
    fn stands_for(&self, shown: &str, text: &str) -> bool {
        let words = self
            .words
            .replace("{count}", &self.count.of(text).to_string());
        let mut parts = words.split("{n}");
        let Some(head) = parts.next() else {
            return false;
        };
        let Some(mut rest) = shown.strip_prefix(head) else {
            return false;
        };
        for part in parts {
            let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if digits == 0 {
                return false;
            }
            let Some(after) = rest[digits..].strip_prefix(part) else {
                return false;
            };
            rest = after;
        }
        rest.is_empty()
    }
}

/// The lines of the screen that make up the composer, found from the bottom
/// so a transcript above cannot be taken for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Region {
    /// The lines between the last line drawn only of `─` and the rule above
    /// it, which may carry a label: Claude Code draws a named session's name
    /// in its top rule, as `──── name ─`, and drops the `─` before a name that
    /// does not fit (` long na… ─`). A label is only text between a space
    /// and a closing run of `─` whose every `─` is drawn in the bottom rule's
    /// own pen, so typed text that ends in `─` is never taken for one.
    BetweenRules,
    /// The lines between the last line beginning with `close` and the line
    /// beginning with `open` above it, each stripped of the `side` border on
    /// both ends.
    Box { open: char, close: char, side: char },
    /// From the last line beginning with a marker to the first blank line.
    ToBlank,
    /// The last line beginning with a marker, alone.
    Line,
    /// From the line beginning with a marker, under the agent's own rule, to
    /// its status line, the last row that shows anything, which begins with
    /// `status`; a rule right above that line, which Hermes draws in a wide
    /// pane alone, is the agent's too. The marker may stand after one word,
    /// the account's name (`coder ❯`).
    /// The status line goes while some of the agent's own panels take the
    /// keys, and the others leave their border as the last row that shows
    /// anything above the composer: with either, no composer is there to type
    /// into, though its empty prompt is still drawn. Those borders begin with
    /// one of `covers`; a box a command printed last ends so too, and the
    /// composer then reads the same until something else is printed. The box
    /// of a resumed conversation's earlier turns, which it prints last, has a
    /// dim border, which none of its panels has, and covers nothing.
    AboveStatus {
        status: &'static str,
        covers: &'static [char],
    },
    /// The lines that begin with `side` right above the last line that begins
    /// with `close`, but the last of them, which is the agent's own (OpenCode
    /// names its agent and its model there). Where that line is `elsewhere`
    /// alone, Enter hands what is typed to something else than the agent, and
    /// no prompt of its is there. The run of one character after `close` says
    /// how wide the lines are: what stands past it on the same rows is a panel
    /// beside the prompt (OpenCode's in a pane wider than 120 columns).
    Bar {
        side: char,
        close: char,
        elsewhere: &'static str,
    },
}

/// A placeholder the agent draws in an empty composer: a line whose visible
/// text begins with `text`, every character of it drawn in `style`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Placeholder {
    pub text: &'static str,
    pub style: Style,
    /// The agent cuts the placeholder at the pane's right edge rather than
    /// wrapping it, as Codex does under 27 columns (`Ask Codex to do`, `Ask
    /// Codex to do anyth`), so a line whose visible text is a start of
    /// `text`, never nothing, reads as the placeholder too. Every character
    /// still has to be in `style`: typed text, even the same words, is not.
    pub cut: bool,
    /// The agent's guess at the operator's next prompt, whose words change
    /// from screen to screen (Claude Code's dim suggestion, Grok's italic
    /// ghost text), rather than a hint it always draws there: what it shows
    /// is the agent's, never typed ([`Input::Suggestion`]).
    pub suggests: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Style {
    /// Any colour or weight: the text alone is the signature.
    Any,
    /// The terminal's dim attribute (SGR 2), never merely a faint colour.
    Dim,
    /// The terminal's italic attribute (SGR 3).
    Italic,
    /// This exact 24-bit foreground colour.
    Rgb(u8, u8, u8),
    /// This entry of the terminal's palette as the foreground: 0-15 for the
    /// basic and bright colours (SGR 30-37 and 90-97, or 38;5;n), up to 255
    /// for the 256-colour palette.
    Palette(u8),
    /// One foreground colour of the agent's theme, whichever it is, and never
    /// the terminal's own, which typed text is in.
    OneColour,
}

/// A foreground colour the terminal was told to draw with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Colour {
    /// One of the terminal's palette entries: 0-15 for the basic and bright
    /// colours, up to 255 for the 256-colour palette.
    Index(u8),
    Rgb(u8, u8, u8),
}

/// What a screen says about the composer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    /// The composer shows nothing of the operator's.
    Empty,
    /// The composer shows text, a paste or anything the declaration does not
    /// name as empty.
    Holds,
    /// No composer as declared is on the screen.
    NotFound,
}

impl Verdict {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Holds => "not_empty",
            Self::NotFound => "not_found",
        }
    }
}

/// Who put what an agent's composer shows there, as one read of its screen
/// tells (`hide pane read`'s `input`, `docs/delivery/pane-commands.md`):
/// the same judgment as [`Composer::judge`], with the agent's own drawing
/// named apart from text someone typed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Input {
    /// Nothing, or only a hint the agent always draws there.
    Empty,
    /// Only the agent's own guess at the next prompt, in the pen its
    /// declaration names for one ([`Placeholder::suggests`]): nobody typed
    /// it.
    Suggestion(String),
    /// Text none of the agent's declared drawings explains: typed or pasted
    /// into the composer and not sent, by whoever typed into the pane.
    Typed(String),
    /// Text whose author Hide cannot tell, because the agent draws its
    /// guesses in a pen typed text can take ([`Composer::unmarked_suggestion`]),
    /// or `None` where no composer as declared is on the screen.
    Unknown(Option<String>),
}

/// The step of [`Composer::judge`] that kept a screen from reading empty,
/// named without anything of the screen's text, so a diagnostic can say why
/// a composer was not read empty.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Miss {
    /// No line drawn only of `─`, where the declaration puts rules.
    NoRule,
    /// A bottom rule with no rule, labelled or not, above it.
    NoTopRule,
    /// No box or marked line where the declaration puts the composer.
    NoRegion,
    /// The composer's first line does not begin with a declared marker.
    NoMarker,
    /// The rows under the composer are not the ones the agent draws there
    /// at rest: a picker, a list, a question or a notice is open under it.
    OpenUnder,
    /// A panel of the agent's stands right above the composer and takes the
    /// keys ([`Region::AboveStatus`]).
    OpenAbove,
    /// A line shows a placeholder's text with a cell in another style.
    PlaceholderStyle,
    /// A line shows text that is none of the placeholders.
    NotPlaceholder,
}

impl Miss {
    const ALL: [Self; 8] = [
        Self::NoRule,
        Self::NoTopRule,
        Self::NoRegion,
        Self::NoMarker,
        Self::OpenUnder,
        Self::OpenAbove,
        Self::PlaceholderStyle,
        Self::NotPlaceholder,
    ];

    pub const fn verdict(self) -> Verdict {
        match self {
            Self::PlaceholderStyle | Self::NotPlaceholder => Verdict::Holds,
            _ => Verdict::NotFound,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::NoRule => "no_rule",
            Self::NoTopRule => "no_top_rule",
            Self::NoRegion => "no_region",
            Self::NoMarker => "no_marker",
            Self::OpenUnder => "open_under",
            Self::OpenAbove => "open_above",
            Self::PlaceholderStyle => "placeholder_style",
            Self::NotPlaceholder => "not_placeholder",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|miss| miss.code() == code)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Pen {
    dim: bool,
    italic: bool,
    /// `None` is the terminal's default foreground.
    fg: Option<Colour>,
}

/// One screen line as characters with the pen each was drawn with. Any
/// whitespace, such as the no-break space Claude Code draws after its
/// marker, is blank.
type Cells = Vec<(char, Pen)>;

#[derive(Clone, Copy, Eq, PartialEq)]
enum LineKind {
    Hint,
    Suggestion,
    Held,
}

struct ComposerLine {
    cells: Cells,
    text: String,
    kind: LineKind,
}

struct Reading {
    lines: Vec<ComposerLine>,
    verdict: Result<(), Miss>,
}

impl Reading {
    fn text_of(&self, kind: LineKind) -> String {
        self.lines
            .iter()
            .filter(|line| line.kind == kind)
            .map(|line| line.text.trim())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Composer {
    /// Whether text the composer is read to hold is certainly in it, because
    /// a glyph or a border of its own marks it. Where rules alone may bound it
    /// (Pi), a menu, a question or a dialog the agent draws in its place reads
    /// as text in it too, so who put that text there is not known from who
    /// typed into the pane.
    pub fn marks_itself(&self) -> bool {
        !self.marker.contains(&"")
    }

    /// Judges a screen read with styling (`pane.read`, format `ansi`,
    /// rows separated by newlines).
    pub fn judge(&self, screen: &str) -> Verdict {
        self.explain(screen)
            .map_or_else(Miss::verdict, |()| Verdict::Empty)
    }

    /// Judges a screen as [`Composer::judge`] does, and says which step kept
    /// it from reading empty.
    pub fn explain(&self, screen: &str) -> Result<(), Miss> {
        self.read(screen).and_then(|(_, reading)| reading.verdict)
    }

    /// The composer's lines on `screen` and the verdict on them, from one
    /// parse of the screen, which [`Composer::explain`], [`Composer::shown`]
    /// and [`Composer::input`] each read: `Err` where no composer as
    /// declared is on the screen, else the lines and the step that kept them
    /// from reading empty, if one did.
    ///
    /// The composer the lines are read by comes with them: this one, or its
    /// other form where this one's rules are not on the screen and that
    /// form's composer is.
    fn read(&self, screen: &str) -> Result<(&Composer, Reading), Miss> {
        let lines: Vec<Cells> = screen.split('\n').map(cells).collect();
        let boxed = self
            .other
            .and_then(|other| Some((other, other.content(&lines).ok()?)));
        match (self.content(&lines), boxed) {
            (Err(Miss::NoRule | Miss::NoTopRule), Some((other, (region, under)))) => {
                Ok((other, other.classify_region(region, &under)))
            }
            (content, boxed) => {
                let (region, under) = content?;
                let reading = self.classify_region(region, &under);
                // Both forms are on the screen. Rules with nothing between
                // them prove no empty prompt while the other form's composer
                // holds something under them: the person's text is there. A
                // box above the rules is one the transcript quotes.
                let ends = |form: &Composer| form.region(&lines).ok().map(|(_, end)| end);
                if reading.verdict.is_ok()
                    && let Some((other, (region, under))) = boxed
                    && ends(other) > ends(self)
                {
                    let theirs = other.classify_region(region, &under);
                    if theirs.verdict.is_err() {
                        return Ok((other, theirs));
                    }
                }
                Ok((self, reading))
            }
        }
    }

    fn classify_region(&self, region: Vec<Cells>, under: &[Cells]) -> Reading {
        let mut verdict = Ok(());
        let mut lines = Vec::with_capacity(region.len());
        for cells in region {
            let text = visible(&cells);
            let shown = text.trim();
            if shown.is_empty() {
                continue;
            }
            let (kind, result) = self.classify(shown, &cells);
            verdict = verdict.and(result);
            lines.push(ComposerLine { cells, text, kind });
        }
        if verdict.is_ok()
            && let Some(rows) = self.under
            && !(under.len() == rows.len()
                && under
                    .iter()
                    .zip(rows)
                    .all(|(line, words)| visible(line).trim_start().starts_with(words)))
        {
            verdict = Err(Miss::OpenUnder);
        }
        if verdict.is_ok() && self.empty_is_drawn {
            if !under.is_empty() {
                verdict = Err(Miss::OpenUnder);
            } else if lines.is_empty() {
                verdict = Err(Miss::NotPlaceholder);
            }
        }
        Reading { lines, verdict }
    }

    fn classify(&self, shown: &str, cells: &Cells) -> (LineKind, Result<(), Miss>) {
        let mut miss = Miss::NotPlaceholder;
        for placeholder in self.empty {
            if placeholder.shows_text(shown) {
                if placeholder.matches_style(cells) {
                    let kind = if placeholder.suggests {
                        LineKind::Suggestion
                    } else {
                        LineKind::Hint
                    };
                    return (kind, Ok(()));
                }
                miss = Miss::PlaceholderStyle;
            }
        }
        (LineKind::Held, Err(miss))
    }

    /// What the composer shows of the operator's, as the same judgment
    /// reads it: `None` when it reads empty, else the text of each line
    /// that is not a placeholder, trimmed, blank lines left out, joined by
    /// new lines; a screen with no composer as declared is the step that
    /// missed it. The text is the screen's, so a line the agent wrapped is
    /// two lines here and a paste it keeps as one mark is that mark: it
    /// names what the composer holds, and two reads of the same composer
    /// give the same text.
    pub fn shown(&self, screen: &str) -> Result<Option<String>, Miss> {
        let (_, reading) = self.read(screen)?;
        match reading.verdict {
            Ok(()) => Ok(None),
            Err(miss) if miss.verdict() == Verdict::NotFound => Err(miss),
            Err(_) => Ok(Some(reading.text_of(LineKind::Held))),
        }
    }

    /// Who put what the composer shows there ([`Input`]), from the same
    /// parse as [`Composer::shown`]: an empty composer that shows only the
    /// agent's guess at the next prompt is that suggestion, text no
    /// placeholder explains is typed, less any cell drawn in a suggestion's
    /// pen (Grok leaves the rest of its guess after typed letters), and a
    /// screen with no composer as declared has no author Hide can name.
    pub fn input(&self, screen: &str) -> Input {
        let Ok((form, reading)) = self.read(screen) else {
            return Input::Unknown(None);
        };
        match reading.verdict {
            Ok(()) => {
                let text = reading.text_of(LineKind::Suggestion);
                return if text.is_empty() {
                    Input::Empty
                } else {
                    Input::Suggestion(text)
                };
            }
            Err(miss) if miss.verdict() == Verdict::NotFound => return Input::Unknown(None),
            Err(_) => {}
        }
        if form.unmarked_suggestion {
            return Input::Unknown(Some(reading.text_of(LineKind::Held)));
        }
        let guessed = |pen: &Pen| {
            form.empty.iter().any(|placeholder| {
                placeholder.suggests
                    && placeholder.style != Style::Any
                    && placeholder.style.marks(pen)
            })
        };
        let typed = reading
            .lines
            .iter()
            .filter(|line| line.kind == LineKind::Held)
            .map(|line| {
                line.cells
                    .iter()
                    .filter(|(_, pen)| !guessed(pen))
                    .map(|(c, _)| *c)
                    .collect::<String>()
                    .trim()
                    .to_owned()
            })
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if typed.is_empty() {
            Input::Unknown(Some(reading.text_of(LineKind::Held)))
        } else {
            Input::Typed(typed)
        }
    }

    /// Whether the composer shows `text` and nothing else: input typed into
    /// it that was never submitted. Whitespace is ignored, since a terminal
    /// wraps and indents pasted lines; a composer declared as one line
    /// (`Region::Line`) shows only the text's first line, which has to be
    /// that line whole. A paste the agent keeps as one mark shows as that
    /// mark alone, with `text`'s line count ([`Composer::pasted`]).
    pub fn holds(&self, screen: &str, text: &str) -> bool {
        matches!(self.draft_or_empty(screen, text), Ok(true))
    }

    /// Returns true for this exact draft, false for an empty composer,
    /// and the same reason as [`Self::explain`] for either a different
    /// draft or an unreadable composer.
    pub fn draft_or_empty(&self, screen: &str, text: &str) -> Result<bool, Miss> {
        let (form, reading) = self.read(screen)?;
        match reading.verdict {
            Ok(()) => Ok(false),
            Err(miss) if miss.verdict() == Verdict::Holds && form.matches_text(&reading, text) => {
                Ok(true)
            }
            Err(miss) => Err(miss),
        }
    }

    fn matches_text(&self, reading: &Reading, text: &str) -> bool {
        if let (Some(mark), [line]) = (&self.pasted, reading.lines.as_slice())
            && mark.stands_for(line.text.trim(), text)
        {
            return true;
        }
        let shown: String = reading
            .lines
            .iter()
            .flat_map(|line| line.text.chars())
            .filter(|c| !c.is_whitespace())
            .collect();
        let squeeze =
            |value: &str| -> String { value.chars().filter(|c| !c.is_whitespace()).collect() };
        if shown.is_empty() {
            return false;
        }
        match self.region {
            Region::Line => text
                .lines()
                .find(|line| !line.trim().is_empty())
                .is_some_and(|first| squeeze(first) == shown),
            _ => squeeze(text) == shown,
        }
    }

    /// The composer's lines on `screen`, its marker and the agent's own
    /// chrome under it taken off, and the rows under it that show anything.
    /// More of those than the agent draws there at rest is something open
    /// under the composer whatever it holds.
    fn content(&self, lines: &[Cells]) -> Result<(Vec<Cells>, Vec<Cells>), Miss> {
        let (mut region, end) = self.region(lines)?;
        let under: Vec<Cells> = lines[end..]
            .iter()
            .filter(|line| !blank(line))
            .cloned()
            .collect();
        if self.under.is_some_and(|rows| under.len() > rows.len()) {
            return Err(Miss::OpenUnder);
        }
        // Nothing at all is the empty composer of an agent that may draw no
        // glyph, as rules with no row between them are.
        let bare = region.is_empty() && self.marker.contains(&"");
        if !self.marker.is_empty() && !bare {
            let first = region.first_mut().ok_or(Miss::NoMarker)?;
            let start = first.iter().take_while(|(c, _)| c.is_whitespace()).count();
            let text: String = first[start..].iter().map(|(c, _)| *c).collect();
            let named = self.name_before_marker(&text);
            let marker = self.marker_of(&text[named..]).ok_or(Miss::NoMarker)?;
            first.drain(..start + text[..named].chars().count() + marker.chars().count());
        }
        Ok((region, under))
    }

    /// The declared marker `text` begins with, standing alone.
    fn marker_of(&self, text: &str) -> Option<&'static str> {
        self.marker.iter().copied().find(|marker| {
            marker.is_empty()
                || text
                    .strip_prefix(marker)
                    .is_some_and(|rest| rest.chars().next().is_none_or(char::is_whitespace))
        })
    }

    /// How many bytes of `text` name the account before the marker, where the
    /// region lets a name stand there; none for any other line.
    fn name_before_marker(&self, text: &str) -> usize {
        if !matches!(self.region, Region::AboveStatus { .. }) || self.marker_of(text).is_some() {
            return 0;
        }
        match text.split_once(' ') {
            Some((name, rest))
                if !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                    && self.marker_of(rest).is_some() =>
            {
                name.len() + 1
            }
            _ => 0,
        }
    }

    /// The composer's lines and the index of the first row under it, past
    /// its closing rule or border.
    fn region(&self, lines: &[Cells]) -> Result<(Vec<Cells>, usize), Miss> {
        let marked = |line: &Cells| self.marker_of(visible(line).trim_start()).is_some();
        match self.region {
            Region::BetweenRules => {
                let bottom = lines.iter().rposition(rule).ok_or(Miss::NoRule)?;
                let pen = lines[bottom]
                    .iter()
                    .find(|(c, _)| *c == '─')
                    .ok_or(Miss::NoRule)?
                    .1;
                let top = lines[..bottom]
                    .iter()
                    .rposition(|line| rule(line) || labelled_rule(line, pen))
                    .ok_or(Miss::NoTopRule)?;
                Ok((lines[top + 1..bottom].to_vec(), bottom + 1))
            }
            Region::Box { open, close, side } => {
                boxed(lines, open, close, side).ok_or(Miss::NoRegion)
            }
            Region::ToBlank => {
                let top = lines.iter().rposition(marked).ok_or(Miss::NoRegion)?;
                let end = lines[top + 1..]
                    .iter()
                    .position(blank)
                    .map_or(lines.len(), |offset| top + 1 + offset);
                Ok((lines[top..end].to_vec(), end))
            }
            Region::Line => {
                let line = lines.iter().rposition(marked).ok_or(Miss::NoRegion)?;
                Ok((vec![lines[line].clone()], line + 1))
            }
            Region::Bar {
                side,
                close,
                elsewhere,
            } => {
                let bottom = lines
                    .iter()
                    .rposition(|line| starts_with(line, close))
                    .ok_or(Miss::NoRegion)?;
                let top = lines[..bottom]
                    .iter()
                    .rposition(|line| !starts_with(line, side))
                    .map_or(0, |row| row + 1);
                let width = closed_width(&lines[bottom], close).ok_or(Miss::NoRegion)?;
                let inner = |line: &Cells| -> Cells {
                    let open = line.iter().position(|(c, _)| *c == side);
                    let mut column = 0;
                    line.iter()
                        .take_while(|(c, _)| {
                            column += c.width().unwrap_or(0);
                            column <= width
                        })
                        .skip(open.map_or(0, |open| open + 1))
                        .copied()
                        .collect()
                };
                let (own, input) = lines[top..bottom].split_last().ok_or(Miss::NoRegion)?;
                if visible(&inner(own)).trim() == elsewhere {
                    return Err(Miss::NoRegion);
                }
                Ok((input.iter().map(inner).collect(), bottom + 1))
            }
            Region::AboveStatus { status, covers } => {
                let shows = |line: &Cells| !blank(line);
                let last = lines.iter().rposition(shows).ok_or(Miss::NoRegion)?;
                if !visible(&lines[last]).starts_with(status) {
                    return Err(Miss::NoRegion);
                }
                let end = if last > 0 && rule(&lines[last - 1]) {
                    last - 1
                } else {
                    last
                };
                let first = |line: &Cells| {
                    let text = visible(line);
                    let text = text.trim_start();
                    self.marker_of(&text[self.name_before_marker(text)..])
                        .is_some()
                };
                // Its own rule, labelled or not, always ends in `─`; a prompt
                // sent before stands under one too, and its closing rule lies
                // between it and the status line.
                let top = (1..end)
                    .rev()
                    .find(|&row| {
                        first(&lines[row]) && visible(&lines[row - 1]).trim_end().ends_with('─')
                    })
                    .filter(|&row| !lines[row..end].iter().any(rule))
                    .ok_or(Miss::NoRegion)?;
                let above = lines[..top - 1].iter().rev().find(|line| shows(line));
                let covering = |line: &Cells| {
                    line.iter()
                        .find(|(c, _)| !c.is_whitespace())
                        .is_some_and(|(c, pen)| covers.contains(c) && !pen.dim)
                };
                if above.is_some_and(covering) {
                    return Err(Miss::OpenAbove);
                }
                Ok((lines[top..end].to_vec(), lines.len()))
            }
        }
    }
}

/// The columns up to the end of the run of one character that follows `close`,
/// each one column wide; `None` for a line that draws none.
fn closed_width(line: &Cells, close: char) -> Option<usize> {
    let at = line.iter().position(|(c, _)| *c == close)?;
    let (fill, _) = line.get(at + 1).filter(|(c, _)| !c.is_whitespace())?;
    let run = line[at + 1..].iter().take_while(|(c, _)| c == fill).count();
    Some(at + 1 + run)
}

/// The lines between the last line beginning with `close` and the line
/// beginning with `open` above it, stripped of the `side` border.
fn boxed(lines: &[Cells], open: char, close: char, side: char) -> Option<(Vec<Cells>, usize)> {
    let bottom = lines.iter().rposition(|line| starts_with(line, close))?;
    let top = lines[..bottom]
        .iter()
        .rposition(|line| starts_with(line, open))?;
    let inner = lines[top + 1..bottom]
        .iter()
        .map(|line| strip_side(line, side))
        .collect::<Option<_>>()?;
    Some((inner, bottom + 1))
}

/// Whether a row of a screen read with styling (as [`Composer::judge`]
/// reads one) shows `text`, whatever its pen.
pub fn screen_shows(screen: &str, text: &str) -> bool {
    screen
        .split('\n')
        .any(|row| visible(&cells(row)).contains(text))
}

impl Placeholder {
    fn matches_style(&self, line: &Cells) -> bool {
        let mut drawn = line.iter().filter(|(c, _)| !c.is_whitespace());
        if self.style == Style::OneColour {
            let colour = drawn.clone().find_map(|(_, pen)| pen.fg);
            return colour.is_some() && drawn.all(|(_, pen)| pen.fg == colour);
        }
        drawn.all(|(_, pen)| self.style.marks(pen))
    }

    /// Whether the line's text is this placeholder's, or for a placeholder
    /// the agent cuts a start of it, whatever its style.
    fn shows_text(&self, shown: &str) -> bool {
        shown.starts_with(self.text)
            || (self.cut && !shown.is_empty() && self.text.starts_with(shown))
    }
}

impl Style {
    /// Whether a cell drawn with `pen` is in this style.
    fn marks(self, pen: &Pen) -> bool {
        match self {
            Self::Any => true,
            Self::Dim => pen.dim,
            Self::Italic => pen.italic,
            Self::Rgb(r, g, b) => pen.fg == Some(Colour::Rgb(r, g, b)),
            Self::Palette(index) => pen.fg == Some(Colour::Index(index)),
            // A line's, never one cell's (`Placeholder::matches_style`).
            Self::OneColour => pen.fg.is_some(),
        }
    }
}

fn visible(line: &Cells) -> String {
    line.iter().map(|(c, _)| *c).collect()
}

fn blank(line: &Cells) -> bool {
    line.iter().all(|(c, _)| c.is_whitespace())
}

fn starts_with(line: &Cells, first: char) -> bool {
    line.iter()
        .find(|(c, _)| !c.is_whitespace())
        .is_some_and(|(c, _)| *c == first)
}

/// A line drawn only of `─`, as a rule around a composer is. A short run is
/// part of a picture, not a rule.
fn rule(line: &Cells) -> bool {
    let text = visible(line);
    let text = text.trim();
    text.chars().count() >= 8 && text.chars().all(|c| c == '─')
}

/// A rule with a label in it, as Claude Code draws a named session's top
/// rule: an optional run of `─` and a space, the label, a space and a
/// closing run of `─`, every `─` of both runs drawn in `pen`, the rule's own. The
/// label's pen is not part of it: after `/color` Claude Code draws the name
/// on the rule's colour instead of in it.
fn labelled_rule(line: &Cells, pen: Pen) -> bool {
    let start = line
        .iter()
        .position(|(c, _)| !c.is_whitespace())
        .unwrap_or(line.len());
    let end = line
        .iter()
        .rposition(|(c, _)| !c.is_whitespace())
        .map_or(start, |index| index + 1);
    let text = &line[start.min(end)..end];
    let is_rule = |(c, cell): &(char, Pen)| *c == '─' && *cell == pen;
    let opening = text.iter().take_while(|cell| is_rule(cell)).count();
    let closing = text.iter().rev().take_while(|cell| is_rule(cell)).count();
    if closing == 0 || opening + closing >= text.len() {
        return false;
    }
    // The label sits between spaces, and the space before it is the line's
    // own indentation once the opening run is dropped.
    let label = &text[opening..text.len() - closing];
    label.last().is_some_and(|(c, _)| *c == ' ')
        && (opening == 0 || label.first().is_some_and(|(c, _)| *c == ' '))
        && label.iter().any(|(c, _)| !c.is_whitespace())
}

/// The line inside a `side` border: everything after the first `side`, and
/// before the last one when the border closes on the right too.
fn strip_side(line: &Cells, side: char) -> Option<Cells> {
    let open = line.iter().position(|(c, _)| *c == side)?;
    let mut inner: Cells = line[open + 1..].to_vec();
    let close = inner.iter().rposition(|(c, _)| *c == side)?;
    inner.truncate(close);
    Some(inner)
}

/// One row of a styled screen as characters with their pen. Only SGR
/// sequences change the pen; every other escape is dropped, and a carriage
/// return ends nothing, since the engine separates rows with newlines.
fn cells(row: &str) -> Cells {
    let mut pen = Pen::default();
    let mut out = Vec::new();
    let mut chars = row.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                Some('[') => {
                    let mut parameters = String::new();
                    let mut last = None;
                    for next in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&next) {
                            last = Some(next);
                            break;
                        }
                        parameters.push(next);
                    }
                    if last == Some('m') {
                        apply(&mut pen, &parameters);
                    }
                }
                Some(']') => {
                    while let Some(next) = chars.next() {
                        if next == '\u{7}' {
                            break;
                        }
                        if next == '\u{1b}' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\r' => {}
            c if c.is_control() => {}
            c => out.push((c, pen)),
        }
    }
    out
}

fn apply(pen: &mut Pen, parameters: &str) {
    let codes: Vec<u16> = parameters
        .split([';', ':'])
        .map(|code| code.parse().unwrap_or(0))
        .collect();
    let mut index = 0;
    while index < codes.len() {
        match codes[index] {
            0 => *pen = Pen::default(),
            2 => pen.dim = true,
            3 => pen.italic = true,
            22 => pen.dim = false,
            23 => pen.italic = false,
            code @ 30..=37 => pen.fg = Some(Colour::Index(code as u8 - 30)),
            code @ 90..=97 => pen.fg = Some(Colour::Index(code as u8 - 90 + 8)),
            39 => pen.fg = None,
            38 => match codes.get(index + 1) {
                Some(2) => {
                    let channel = |offset: usize| {
                        codes
                            .get(index + offset)
                            .and_then(|value| u8::try_from(*value).ok())
                    };
                    pen.fg = channel(2)
                        .zip(channel(3))
                        .zip(channel(4))
                        .map(|((r, g), b)| Colour::Rgb(r, g, b));
                    index += 4;
                }
                Some(5) => {
                    pen.fg = codes
                        .get(index + 2)
                        .and_then(|value| u8::try_from(*value).ok())
                        .map(Colour::Index);
                    index += 2;
                }
                _ => {}
            },
            48 | 58 => match codes.get(index + 1) {
                Some(2) => index += 4,
                Some(5) => index += 2,
                _ => {}
            },
            _ => {}
        }
        index += 1;
    }
}
