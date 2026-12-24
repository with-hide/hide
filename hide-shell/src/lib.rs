//! How a shell reads one command line: its simple commands as words with
//! quoting removed, split at its command separators, with redirections,
//! heredoc bodies and comments set aside. The shell is named by its
//! [`Syntax`], a POSIX shell's or PowerShell's, and every difference between
//! the two (the escape character, the quotes, the separators) is read here:
//! a caller gets the same words whichever shell the line was written for.
//! In a POSIX line the commands a heredoc body substitutes when its end word
//! is unquoted are kept, since the shell runs them.
//!
//! The hooks read an agent's shell call through it before the call runs
//! (`hide-agent-hooks`: the opener guard, the guardrails and the plan
//! record), and the session reader reads the calls a session file
//! recorded through it (`hide-session`, the pull requests a call names). It
//! reads text only: it starts nothing, opens nothing and keeps no state.
//! [`quote`] is the other direction, how a word is written for a shell to
//! read it back. [`retired`] is what one program's words mean once a line
//! is read: the `hide` command line's retired spellings, which every reader
//! of a `hide` command reads its words through.

mod powershell;
pub mod quote;
pub mod retired;

/// The syntax of the shell that reads a line: the one place a shell's kind
/// is named, for reading a line ([`shell_line`]) and for writing a word
/// ([`Syntax::single_quoted`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Syntax {
    /// sh, bash, zsh and fish, Git Bash on Windows included: `\` escapes the
    /// next character.
    Posix,
    /// Windows PowerShell and PowerShell 7: `` ` `` escapes, `\` is a plain
    /// character, and a single-quoted string ends only at an undoubled quote.
    PowerShell,
}

impl Syntax {
    /// The syntaxes a command line an agent runs on this system may be
    /// written in: a POSIX shell's everywhere (Git Bash on Windows), and
    /// PowerShell's too on Windows, where Codex runs its commands in it.
    pub const ON_THIS_SYSTEM: &'static [Self] = if cfg!(windows) {
        &[Self::Posix, Self::PowerShell]
    } else {
        &[Self::Posix]
    };

    /// The syntax of the shell a program name names (`pwsh`, `powershell.exe`,
    /// `/bin/zsh`, `-bash` as a login shell's), in any case. cmd.exe reads
    /// neither syntax, so it has none.
    pub fn of_program(name: &str) -> Option<Self> {
        // A shell's name is matched without case, as PowerShell finds a
        // program.
        match Self::PowerShell.program(name).trim_start_matches('-') {
            "pwsh" | "powershell" => Some(Self::PowerShell),
            "cmd" => None,
            _ => Some(Self::Posix),
        }
    }

    /// A word as a path with `/` between its names. PowerShell takes `\`
    /// and `/` alike as the separator on every system (`about_Path_Syntax`;
    /// pwsh on macOS and Linux turns `\` into `/`), so `.\.env` is `./.env`,
    /// `C:\repo` is `C:/repo` and `~\.ssh` is `~/.ssh`; a POSIX word is the
    /// path as written.
    pub fn path_word(self, word: &str) -> std::borrow::Cow<'_, str> {
        match self {
            Self::PowerShell if word.contains('\\') => word.replace('\\', "/").into(),
            _ => word.into(),
        }
    }

    /// The parts of one command word that may name a path, the word itself
    /// first: the value of a `--name=value` or `NAME=value` word in both
    /// shells, and in PowerShell also the value of a `-Name:value`
    /// parameter (`-LiteralPath:.\.env`) and each item of a comma-separated
    /// array (`README.md,.env`, `about_Parameters`, `about_Arrays`). A
    /// variable in a value is left in it: neither shell's value is known
    /// before it runs.
    pub fn path_values(self, word: &str) -> Vec<&str> {
        let mut values = vec![word];
        if let Some((_, value)) = word.split_once('=') {
            values.push(value);
        }
        if self == Self::PowerShell {
            if word.starts_with('-')
                && let Some((_, value)) = word.split_once(':')
            {
                values.push(value);
            }
            let items: Vec<&str> = values
                .iter()
                .filter(|value| value.contains(','))
                .flat_map(|value| value.split(','))
                .collect();
            values.extend(items);
        }
        values
    }

    /// The name a command word calls, as this shell finds it: the word's
    /// file name without `.exe`, and in PowerShell in lower case, since
    /// PowerShell finds a cmdlet, an alias and on Windows a program without
    /// case (`Set-Location`, `CD`, `Git.exe`). The one place a command's
    /// name is read from its word.
    pub fn program(self, word: &str) -> String {
        let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
        let name = match self {
            Self::Posix => name.to_owned(),
            Self::PowerShell => name.to_lowercase(),
        };
        // `.exe` is four ASCII bytes, so cutting them keeps a character whole.
        if name.to_ascii_lowercase().ends_with(".exe") {
            name[..name.len() - 4].to_owned()
        } else {
            name
        }
    }

    /// Whether `program`, a name [`Syntax::program`] gave, moves the
    /// shell's working folder for the commands after it, and where it goes
    /// when it names no folder: `cd` and `pushd`, and in PowerShell also
    /// `Set-Location` with its aliases `sl` and `chdir`, and `Push-Location`
    /// (`about_Aliases`). A bare `cd` or `Set-Location` goes home, as a
    /// POSIX shell and PowerShell 7 do; Windows PowerShell 5.1 stays.
    pub fn changes_folder(self, program: &str) -> Option<BareFolder> {
        match (self, program) {
            (_, "cd") => Some(BareFolder::Home),
            (_, "pushd") => Some(BareFolder::Stays),
            (Self::PowerShell, "chdir" | "sl" | "set-location") => Some(BareFolder::Home),
            (Self::PowerShell, "push-location") => Some(BareFolder::Stays),
            _ => None,
        }
    }
}

/// Where a command that moves the working folder goes when it names no
/// folder ([`Syntax::changes_folder`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BareFolder {
    Home,
    Stays,
}

/// The simple commands of a shell line, each as its words with quoting
/// removed. A substitution (`$(...)`, a POSIX `` `...` ``) stays inside its
/// word as the text it was written with: it is not parsed.
pub fn simple_commands(text: &str, syntax: Syntax) -> Vec<Vec<String>> {
    shell_line(text, syntax).commands
}

/// A shell line as [`simple_commands`] reads it, with the file each
/// redirection names (`< f`, `> f`, `2>> f`, `&> f`) kept beside the index of
/// the command it belongs to: `cat < .env` names `.env` as much as
/// `cat .env` does.
pub struct ShellLine {
    pub commands: Vec<Vec<String>>,
    pub targets: Vec<(usize, String)>,
    /// The targets a redirection writes (`>`, `>>`, `>|`, `&>`, `<>`), a
    /// part of `targets`, beside the index of the command each belongs to.
    pub writes: Vec<(usize, String)>,
    /// For each command, whether running the line can skip it: it follows
    /// `&&` or `||` in its list, sits in an `if`, loop or `case` body, or in
    /// a function.
    pub conditional: Vec<bool>,
    /// The text of each `$(...)` command substitution, which the shell runs
    /// as a line of its own, and whether its command is conditional. A
    /// heredoc body whose end word is unquoted substitutes too.
    pub substitutions: Vec<(bool, String)>,
    /// The line holds an `||`: a command that runs only when another failed.
    pub fallback: bool,
    /// The text of each `` `...` `` command substitution read outside single
    /// quotes, which the shell runs as a line of its own.
    pub backquoted: Vec<String>,
    /// For each command, how it follows the command before it.
    pub joins: Vec<Join>,
    /// For each command, the `( ... )` subshells it runs in, outermost
    /// first, each numbered in the order it opened: what a command changes
    /// in its shell (`cd`) ends with its subshell.
    pub scopes: Vec<Vec<usize>>,
    /// For each command, whether it sits in an `if`, loop or `case` body or
    /// in a function, which may run it more than once, or after the rest.
    pub bodies: Vec<bool>,
    /// The line defines a function, which a later word may call.
    pub functions: bool,
    /// An `&`, or PowerShell's `Start-Process` or `Start-Job`, lets a command
    /// go on beside the line, which may end before it does.
    pub background: bool,
    /// A redirection has no word after it: the line's end, a list separator
    /// or another operator stands where its file should be (`echo x >`,
    /// `cmd >> ; hide ps`, `> >& f`). The commands are read as before, for a
    /// reader that looks for what a shell might run; a reader that must not
    /// pass a redirection spelling it does not know (Desk's `hide` line)
    /// treats the line as one it cannot read.
    pub missing_target: bool,
}

impl ShellLine {
    /// A line with no commands: what a line the shell refuses to run reads as.
    fn empty() -> Self {
        Self {
            commands: Vec::new(),
            targets: Vec::new(),
            writes: Vec::new(),
            conditional: Vec::new(),
            substitutions: Vec::new(),
            fallback: false,
            backquoted: Vec::new(),
            joins: Vec::new(),
            scopes: Vec::new(),
            bodies: Vec::new(),
            functions: false,
            background: false,
            missing_target: false,
        }
    }
}

/// How a command follows the one before it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Join {
    /// It starts the line or follows `;`, `&` or a newline: it runs
    /// whatever the command before it did.
    List,
    /// After `&&`: it runs only when the command before it succeeded.
    And,
    /// After `||`: it runs only when the command before it failed.
    Or,
    /// After `|`: it reads the output of the command before it.
    Pipe,
}

/// A line as `syntax`'s shell reads it. A line the shell would refuse to run
/// (a quote, a substitution or a here-string it ends inside) reads as no
/// commands at all.
pub fn shell_line(text: &str, syntax: Syntax) -> ShellLine {
    match syntax {
        Syntax::Posix => Lexer::new(text).run(),
        Syntax::PowerShell => powershell::read(text),
    }
}

struct Lexer {
    chars: Vec<char>,
    at: usize,
    commands: Vec<Vec<String>>,
    words: Vec<String>,
    word: String,
    in_word: bool,
    /// The word after a redirection operator is its target, not an argument.
    drop_next: bool,
    /// Whether that word names a file (`<`, `>`), not a here-string's text.
    next_is_file: bool,
    /// Whether that file is written, not only read.
    next_is_write: bool,
    /// Whether that word follows `>&` or `<&`: a descriptor (`2>&1`, `<&-`)
    /// names no file, any other word does (`>& out` writes `out`).
    next_is_descriptor: bool,
    targets: Vec<(usize, String)>,
    writes: Vec<(usize, String)>,
    /// The word after `<<` names the heredoc's end; `true` strips leading tabs.
    heredoc_next: Option<bool>,
    /// Each heredoc the line opened: its end word, whether it strips leading
    /// tabs, and whether its end word was quoted, which keeps its body text.
    heredocs: Vec<(String, bool, bool)>,
    /// The current word holds a quote or a backslash.
    word_quoted: bool,
    /// A quote, backtick or `$(` that the text ended inside. A shell reads such
    /// a line as a syntax error and runs none of it, so nothing in it is a launch.
    unclosed: bool,
    /// A redirection with no word after it ([`ShellLine::missing_target`]).
    missing_target: bool,
    substitutions: Vec<(bool, String)>,
    /// The current command's substitutions, which take its state when it ends.
    pending_substitutions: Vec<String>,
    backquoted: Vec<String>,
    conditional: Vec<bool>,
    /// An `||` has been read.
    fallback: bool,
    /// The current list has passed `&&` or `||`.
    and_or: bool,
    /// An `&&`, `||` or `|` still waits for its command, which may follow a
    /// newline.
    operator_open: bool,
    /// Open `if`, loop and `case` bodies.
    compound: usize,
    /// A function was just named; the group that follows is its body,
    /// which runs only when called.
    function_next: bool,
    /// Each open `{` group: `and_or` where it opened, and whether it is a
    /// function's body.
    braces: Vec<(bool, bool)>,
    /// Each open `(` subshell: `and_or` where it opened, whether it is a
    /// function's body, and its number.
    subshells: Vec<(bool, bool, usize)>,
    /// How many subshells have opened.
    opened: usize,
    /// How the next command follows the one before it.
    join: Join,
    joins: Vec<Join>,
    scopes: Vec<Vec<usize>>,
    bodies: Vec<bool>,
    functions: bool,
    background: bool,
}

impl Lexer {
    fn new(text: &str) -> Self {
        Self {
            chars: text.chars().collect(),
            at: 0,
            commands: Vec::new(),
            words: Vec::new(),
            word: String::new(),
            in_word: false,
            drop_next: false,
            next_is_file: false,
            next_is_write: false,
            next_is_descriptor: false,
            targets: Vec::new(),
            writes: Vec::new(),
            heredoc_next: None,
            heredocs: Vec::new(),
            word_quoted: false,
            unclosed: false,
            missing_target: false,
            substitutions: Vec::new(),
            pending_substitutions: Vec::new(),
            backquoted: Vec::new(),
            conditional: Vec::new(),
            fallback: false,
            and_or: false,
            operator_open: false,
            compound: 0,
            function_next: false,
            braces: Vec::new(),
            subshells: Vec::new(),
            opened: 0,
            join: Join::List,
            joins: Vec::new(),
            scopes: Vec::new(),
            bodies: Vec::new(),
            functions: false,
            background: false,
        }
    }

    fn is_conditional(&self) -> bool {
        self.and_or
            || self.compound > 0
            || self
                .braces
                .iter()
                .map(|&(and_or, body)| (and_or, body))
                .chain(
                    self.subshells
                        .iter()
                        .map(|&(and_or, body, _)| (and_or, body)),
                )
                .any(|(and_or, body)| and_or || body)
    }

    /// Whether a command here runs in an `if`, loop or `case` body or in a
    /// function.
    fn in_body(&self) -> bool {
        self.compound > 0
            || self.braces.iter().any(|&(_, body)| body)
            || self.subshells.iter().any(|&(_, body, _)| body)
    }

    fn peek(&self, offset: usize) -> Option<char> {
        self.chars.get(self.at + offset).copied()
    }

    fn run(mut self) -> ShellLine {
        while let Some(c) = self.peek(0) {
            match c {
                '\\' => self.backslash(),
                '\'' => self.single_quoted(),
                '"' => self.double_quoted(),
                '`' => self.backtick(),
                '$' if self.peek(1) == Some('(') => {
                    self.word.push('$');
                    self.in_word = true;
                    self.at += 1;
                    self.parenthesized();
                }
                ' ' | '\t' => {
                    self.end_word();
                    self.at += 1;
                }
                '\n' => {
                    self.end_command();
                    self.and_or &= self.operator_open;
                    if !self.operator_open {
                        self.join = Join::List;
                    }
                    self.at += 1;
                    self.heredoc_bodies();
                }
                '#' if !self.in_word => {
                    self.comment();
                }
                // `name()` names a function; the group after it is its body.
                '(' if self.peek(1) == Some(')') => {
                    self.end_command();
                    self.function_next = true;
                    self.functions = true;
                    self.at += 2;
                }
                ';' | '|' | '(' | ')' => {
                    self.end_command();
                    self.at += 1;
                    // `&&`-style doubling of the same character is one operator.
                    let doubled = matches!(c, ';' | '|') && self.peek(0) == Some(c);
                    // `|&` is a pipe that carries stderr too, not a background job.
                    if doubled || (c == '|' && self.peek(0) == Some('&')) {
                        self.at += 1;
                    }
                    self.operator_open = c == '|';
                    match c {
                        ';' => {
                            self.and_or = false;
                            self.join = Join::List;
                        }
                        '|' if doubled => {
                            self.and_or = true;
                            self.fallback = true;
                            self.join = Join::Or;
                        }
                        '|' => self.join = Join::Pipe,
                        // The subshell's first command follows what came
                        // before the subshell.
                        '(' => {
                            let body = std::mem::take(&mut self.function_next);
                            self.opened += 1;
                            self.subshells.push((
                                std::mem::take(&mut self.and_or),
                                body,
                                self.opened,
                            ));
                        }
                        ')' => {
                            if let Some((outer, _, _)) = self.subshells.pop() {
                                self.and_or = outer;
                            }
                        }
                        _ => {}
                    }
                }
                '&' => {
                    self.ampersand();
                }
                '<' | '>' => {
                    self.redirection(c);
                }
                other => {
                    self.word.push(other);
                    self.in_word = true;
                    self.at += 1;
                }
            }
        }
        self.end_command();
        if self.unclosed {
            return ShellLine::empty();
        }
        ShellLine {
            commands: self.commands,
            targets: self.targets,
            writes: self.writes,
            conditional: self.conditional,
            substitutions: self.substitutions,
            fallback: self.fallback,
            backquoted: self.backquoted,
            joins: self.joins,
            scopes: self.scopes,
            bodies: self.bodies,
            functions: self.functions,
            background: self.background,
            missing_target: self.missing_target,
        }
    }

    fn end_word(&mut self) {
        if !self.in_word {
            return;
        }
        let word = std::mem::take(&mut self.word);
        self.in_word = false;
        let quoted = std::mem::take(&mut self.word_quoted);
        if let Some(strip) = self.heredoc_next.take() {
            self.heredocs.push((word, strip, quoted));
        } else if self.drop_next {
            self.drop_next = false;
            let writes = std::mem::take(&mut self.next_is_write);
            let descriptor = std::mem::take(&mut self.next_is_descriptor) && is_descriptor(&word);
            if std::mem::take(&mut self.next_is_file) && !descriptor {
                if writes {
                    self.writes.push((self.commands.len(), word.clone()));
                }
                self.targets.push((self.commands.len(), word));
            }
        } else {
            self.words.push(word);
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        self.refuse_missing_word();
        self.drop_next = false;
        self.next_is_file = false;
        self.next_is_write = false;
        self.next_is_descriptor = false;
        self.heredoc_next = None;
        let mut conditional = self.is_conditional();
        if !self.words.is_empty() {
            let words = std::mem::take(&mut self.words);
            // Words that open or close a body, past the keywords before them.
            // A group opens before its first command; an `if` or loop body
            // opens after the command that tests it.
            let mut opens = 0;
            let mut at = 0;
            while let Some(word) = words.get(at) {
                match word.as_str() {
                    "if" | "while" | "until" | "for" | "select" | "case" => opens += 1,
                    "fi" | "done" | "esac" => self.compound = self.compound.saturating_sub(1),
                    "function" => {
                        self.function_next = true;
                        self.functions = true;
                        // `function name {`: the name, then the group.
                        at += 2;
                        continue;
                    }
                    "{" => {
                        let body = std::mem::take(&mut self.function_next);
                        self.braces.push((std::mem::take(&mut self.and_or), body));
                    }
                    "}" => {
                        if let Some((outer, _)) = self.braces.pop() {
                            self.and_or = outer;
                        }
                    }
                    "then" | "else" | "elif" | "do" | "!" | "time" => {}
                    _ => break,
                }
                at += 1;
            }
            conditional = self.is_conditional();
            self.conditional.push(conditional);
            self.bodies.push(self.in_body());
            self.joins
                .push(std::mem::replace(&mut self.join, Join::List));
            self.scopes.push(
                self.subshells
                    .iter()
                    .map(|&(_, _, number)| number)
                    .collect(),
            );
            self.compound += opens;
            self.commands.push(words);
            self.operator_open = false;
        }
        let pending = std::mem::take(&mut self.pending_substitutions);
        self.substitutions
            .extend(pending.into_iter().map(|text| (conditional, text)));
    }

    fn backslash(&mut self) {
        self.at += 1;
        match self.peek(0) {
            // A backslash before a newline joins the lines.
            Some('\n') => self.at += 1,
            Some(escaped) => {
                self.word_quoted = true;
                self.word.push(escaped);
                self.in_word = true;
                self.at += 1;
            }
            None => {}
        }
    }

    fn single_quoted(&mut self) {
        self.in_word = true;
        self.word_quoted = true;
        self.at += 1;
        while let Some(c) = self.peek(0) {
            self.at += 1;
            if c == '\'' {
                return;
            }
            self.word.push(c);
        }
        self.unclosed = true;
    }

    fn double_quoted(&mut self) {
        self.in_word = true;
        self.word_quoted = true;
        self.at += 1;
        while let Some(c) = self.peek(0) {
            match c {
                '"' => {
                    self.at += 1;
                    return;
                }
                '\\' => {
                    self.at += 1;
                    match self.peek(0) {
                        Some('\n') => self.at += 1,
                        Some(escaped @ ('"' | '\\' | '$' | '`')) => {
                            self.word.push(escaped);
                            self.at += 1;
                        }
                        _ => self.word.push('\\'),
                    }
                }
                '$' if self.peek(1) == Some('(') => {
                    self.word.push('$');
                    self.at += 1;
                    self.parenthesized();
                }
                '`' => self.backtick(),
                other => {
                    self.word.push(other);
                    self.at += 1;
                }
            }
        }
        self.unclosed = true;
    }

    /// `` `...` ``, copied into the word as written; its text, with the
    /// backslash before `` ` ``, `\\` and `$` removed as the shell removes it,
    /// is kept in `backquoted`.
    fn backtick(&mut self) {
        self.in_word = true;
        self.word.push('`');
        self.at += 1;
        let mut text = String::new();
        while let Some(c) = self.peek(0) {
            self.at += 1;
            self.word.push(c);
            match c {
                '`' => {
                    self.backquoted.push(text);
                    return;
                }
                '\\' => {
                    if let Some(escaped) = self.peek(0) {
                        self.word.push(escaped);
                        self.at += 1;
                        if !matches!(escaped, '`' | '\\' | '$') {
                            text.push('\\');
                        }
                        text.push(escaped);
                    }
                }
                other => text.push(other),
            }
        }
        self.unclosed = true;
    }

    /// `(...)` after a `$`, copied into the word as written, to its matching
    /// parenthesis; quotes inside it keep their own parentheses out of the count.
    fn parenthesized(&mut self) {
        let start = self.word.len();
        let mut depth = 0usize;
        // The heredocs this substitution opened: their bodies are text, so a
        // quote or a parenthesis in one does not count.
        let mut heredocs: Vec<(String, bool)> = Vec::new();
        while let Some(c) = self.peek(0) {
            self.at += 1;
            self.word.push(c);
            match c {
                // `<<<` is a here-string: no body follows.
                '<' if self.peek(0) == Some('<') && self.peek(1) == Some('<') => {
                    self.word.push_str("<<");
                    self.at += 2;
                }
                '<' if self.peek(0) == Some('<') => {
                    if let Some(heredoc) = self.nested_heredoc_start() {
                        heredocs.push(heredoc);
                    }
                }
                '\n' => self.skip_nested_heredoc_bodies(&mut heredocs),
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        // Between this `(` and its `)`.
                        self.pending_substitutions
                            .push(self.word[start + 1..self.word.len() - 1].to_owned());
                        return;
                    }
                }
                '\\' => {
                    if let Some(escaped) = self.peek(0) {
                        self.word.push(escaped);
                        self.at += 1;
                    }
                }
                '\'' | '"' => {
                    let mut closed = false;
                    while let Some(inner) = self.peek(0) {
                        self.at += 1;
                        self.word.push(inner);
                        if inner == c {
                            closed = true;
                            break;
                        }
                        if inner == '\\'
                            && c == '"'
                            && let Some(escaped) = self.peek(0)
                        {
                            self.word.push(escaped);
                            self.at += 1;
                        }
                    }
                    if !closed {
                        self.unclosed = true;
                    }
                }
                _ => {}
            }
        }
        self.unclosed = true;
    }

    /// After the first `<` of a `<<` inside `$(...)`: copies the operator and
    /// the delimiter word into the substitution's text and returns the
    /// delimiter, with whether leading tabs are stripped (`<<-`).
    fn nested_heredoc_start(&mut self) -> Option<(String, bool)> {
        self.word.push('<');
        self.at += 1;
        let strip = self.peek(0) == Some('-');
        if strip {
            self.word.push('-');
            self.at += 1;
        }
        while let Some(c @ (' ' | '\t')) = self.peek(0) {
            self.word.push(c);
            self.at += 1;
        }
        let mut delimiter = String::new();
        let quote = self.peek(0).filter(|c| matches!(c, '\'' | '"'));
        if let Some(quote) = quote {
            self.word.push(quote);
            self.at += 1;
            while let Some(c) = self.peek(0) {
                self.word.push(c);
                self.at += 1;
                if c == quote {
                    break;
                }
                delimiter.push(c);
            }
        } else {
            // The delimiter is the word a shell reads: quotes and backslashes in
            // it are removed (`\EOF`, `E"OF"`).
            while let Some(c) = self.peek(0) {
                if c.is_whitespace() || matches!(c, ')' | ';' | '|' | '&' | '<' | '>') {
                    break;
                }
                self.word.push(c);
                self.at += 1;
                match c {
                    '\\' => {
                        if let Some(escaped) = self.peek(0) {
                            self.word.push(escaped);
                            self.at += 1;
                            delimiter.push(escaped);
                        }
                    }
                    '\'' | '"' => {}
                    other => delimiter.push(other),
                }
            }
        }
        (!delimiter.is_empty()).then_some((delimiter, strip))
    }

    /// After a newline inside `$(...)`: copies the body of each heredoc the
    /// line opened, to its delimiter line, into the substitution's text.
    fn skip_nested_heredoc_bodies(&mut self, heredocs: &mut Vec<(String, bool)>) {
        for (end, strip) in std::mem::take(heredocs) {
            while self.at < self.chars.len() {
                let start = self.at;
                let stop = self.chars[start..]
                    .iter()
                    .position(|c| *c == '\n')
                    .map_or(self.chars.len(), |offset| start + offset);
                let next = (stop + 1).min(self.chars.len());
                let line: String = self.chars[start..stop].iter().collect();
                self.word.extend(self.chars[start..next].iter());
                self.at = next;
                let line = if strip {
                    line.trim_start_matches('\t')
                } else {
                    line.as_str()
                };
                if line == end {
                    break;
                }
            }
        }
    }

    fn comment(&mut self) {
        while let Some(c) = self.peek(0) {
            if c == '\n' {
                return;
            }
            self.at += 1;
        }
    }

    fn ampersand(&mut self) {
        if self.peek(1) == Some('>') {
            // `&>` and `&>>` send both streams to the next word.
            self.end_word();
            self.refuse_missing_word();
            self.at += 2;
            if self.peek(0) == Some('>') {
                self.at += 1;
            }
            self.clobber();
            self.drop_next = true;
            self.next_is_file = true;
            self.next_is_write = true;
        } else {
            self.end_command();
            self.at += 1;
            self.and_or = self.peek(0) == Some('&');
            self.operator_open = self.and_or;
            self.join = if self.and_or { Join::And } else { Join::List };
            if self.and_or {
                self.at += 1;
            } else {
                self.background = true;
            }
        }
    }

    /// `<`, `>` and their forms. A number just before it is the descriptor, not
    /// an argument; the word after it is the target (or, for `<<`, the heredoc's
    /// end, whose body follows the line).
    fn redirection(&mut self, c: char) {
        if self.in_word && !self.word.is_empty() && self.word.chars().all(|d| d.is_ascii_digit()) {
            self.word.clear();
            self.in_word = false;
        } else {
            self.end_word();
        }
        self.refuse_missing_word();
        self.at += 1;
        if c == '<' && self.peek(0) == Some('<') {
            self.at += 1;
            match self.peek(0) {
                // `<<<` is a here-string: one word, not a body.
                Some('<') => {
                    self.at += 1;
                    self.drop_next = true;
                    self.next_is_file = false;
                }
                Some('-') => {
                    self.at += 1;
                    self.heredoc_next = Some(true);
                }
                _ => self.heredoc_next = Some(false),
            }
            return;
        }
        // `>&2` duplicates a descriptor and names no file, but `>& out` (and
        // zsh's `>&! out`, `>&| out`) writes `out` with both streams, and
        // zsh's `>>& out` appends both to `out`, whatever word it is.
        let append_both = c == '>' && self.peek(0) == Some('>') && self.peek(1) == Some('&');
        let descriptor = !append_both && self.peek(0) == Some('&');
        let writes = c == '>' || self.peek(0) == Some('>');
        if append_both {
            self.at += 2;
            self.clobber();
        } else {
            let first = self.peek(0);
            if matches!(first, Some('>' | '&' | '|')) || (c == '<' && first == Some('>')) {
                self.at += 1;
            }
            // zsh's `>!`, `>>|`, `>>!`, `>&|` and `>&!`; `>|` already ends
            // with its `|`.
            if c == '>' && first != Some('|') {
                self.clobber();
            }
        }
        self.drop_next = true;
        self.next_is_file = true;
        self.next_is_write = writes;
        self.next_is_descriptor = descriptor;
    }

    /// A redirection whose word never came: a list separator, the line's
    /// end or another operator stands where it should be.
    fn refuse_missing_word(&mut self) {
        if self.drop_next || self.heredoc_next.is_some() {
            self.missing_target = true;
        }
    }

    /// zsh's `!` or `|` after a redirection that writes (`>!`, `>>|`,
    /// `>&!`, `&>|`, `>>&!`), which overrides `noclobber`. bash reads that
    /// `!` as the file's name instead, so it is a write to `!` too,
    /// whichever shell runs the line.
    fn clobber(&mut self) {
        match self.peek(0) {
            Some('|') => self.at += 1,
            Some('!') => {
                self.at += 1;
                self.writes.push((self.commands.len(), "!".to_owned()));
                self.targets.push((self.commands.len(), "!".to_owned()));
            }
            _ => {}
        }
    }

    /// After a newline, skips the body of each heredoc the line opened,
    /// keeping what a body with an unquoted end word substitutes.
    fn heredoc_bodies(&mut self) {
        for (end, strip, quoted) in std::mem::take(&mut self.heredocs) {
            let mut body = String::new();
            while self.at < self.chars.len() {
                let start = self.at;
                let stop = self.chars[start..]
                    .iter()
                    .position(|c| *c == '\n')
                    .map_or(self.chars.len(), |offset| start + offset);
                self.at = (stop + 1).min(self.chars.len());
                let line: String = self.chars[start..stop].iter().collect();
                let line = if strip {
                    line.trim_start_matches('\t')
                } else {
                    line.as_str()
                };
                if line == end {
                    break;
                }
                body.push_str(line);
                body.push('\n');
            }
            if !quoted {
                self.expand_body(&body);
            }
        }
    }

    /// The substitutions a heredoc body runs, read as the shell expands it:
    /// like text in double quotes, with no quote that ends it.
    fn expand_body(&mut self, body: &str) {
        let mut inner = Lexer::new(body);
        while let Some(c) = inner.peek(0) {
            match c {
                '\\' => inner.at += 2,
                '$' if inner.peek(1) == Some('(') => {
                    inner.word.push('$');
                    inner.at += 1;
                    inner.parenthesized();
                }
                '`' => inner.backtick(),
                _ => inner.at += 1,
            }
        }
        self.unclosed |= inner.unclosed;
        let conditional = self.conditional.last().copied().unwrap_or(false);
        self.substitutions.extend(
            inner
                .pending_substitutions
                .into_iter()
                .map(|text| (conditional, text)),
        );
        self.backquoted.extend(inner.backquoted);
    }
}

pub fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name.chars().enumerate().all(|(index, c)| {
                c == '_' || c.is_ascii_alphabetic() || (index > 0 && c.is_ascii_digit())
            })
    })
}

/// A command's words from its program on: without the `NAME=value` words a
/// shell takes as the environment of the command that follows, the prefix
/// words [`is_prefix`] names, and a wrapper's own options with their values
/// (`command -- git`, `env -u NAME git`, `exec -a name git`).
pub fn command_words(words: &[String], compound: bool) -> &[String] {
    let mut wrapper = None;
    let mut at = 0;
    while let Some(word) = words.get(at) {
        if is_assignment(word) {
            at += 1;
        } else if wrapper == Some("command") && command_looks_up(word) {
            // `command -v` and `-V` only say what a name would run.
            return &words[words.len()..];
        } else if let Some(taken) = wrapper.and_then(|wrapper| wrapper_option(wrapper, word)) {
            at += taken;
        } else if is_prefix(word, compound) {
            wrapper = Some(word.as_str());
            at += 1;
        } else {
            break;
        }
    }
    &words[at.min(words.len())..]
}

/// Whether an option of `command` makes it look a name up rather than run
/// it (`-v`, `-V`, and a cluster holding either, such as `-pv`).
fn command_looks_up(word: &str) -> bool {
    word.strip_prefix('-')
        .is_some_and(|letters| !letters.starts_with('-') && letters.contains(['v', 'V']))
}

/// How many words an option of a wrapper takes, itself included; `None` for
/// a word that is no option of it. `env -S` takes a whole command line as
/// its value, which is not read, as `bash -c`'s is not.
fn wrapper_option(wrapper: &str, word: &str) -> Option<usize> {
    if !word.starts_with('-') {
        return None;
    }
    match wrapper {
        "env" => Some(match word {
            "-u" | "-C" | "-P" | "-S" | "--unset" | "--chdir" | "--split-string" => 2,
            _ => 1,
        }),
        "exec" => Some(if word == "-a" { 2 } else { 1 }),
        "command" | "time" | "nohup" => Some(1),
        _ => None,
    }
}

/// Words a shell puts before a command without changing which command runs:
/// the keywords that open a compound command's body, and the wrappers that
/// run the next word as it is.
pub fn is_prefix(word: &str, compound: bool) -> bool {
    matches!(word, "time" | "exec" | "command" | "nohup" | "env")
        || (compound
            && matches!(
                word,
                "if" | "then" | "elif" | "else" | "while" | "until" | "do" | "{" | "!"
            ))
}

/// The word after `>&` or `<&` that names a descriptor, not a file: digits
/// alone, or `-`, which closes one. bash's `>&2-` moves descriptor 2, but
/// zsh writes a file named `2-`, so that reads as a file.
fn is_descriptor(word: &str) -> bool {
    word == "-" || (!word.is_empty() && word.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrappers_own_options_and_their_values_are_not_the_program() {
        let program = |line: &str| {
            let words: Vec<String> = line.split(' ').map(str::to_owned).collect();
            command_words(&words, true).first().cloned()
        };
        for line in [
            "glab mr merge 3",
            "command -- glab mr merge 3",
            "command -p glab mr merge 3",
            "env -u NAME glab mr merge 3",
            "env -i PATH=/usr/bin glab mr merge 3",
            "env --unset=NAME -C /tmp glab mr merge 3",
            "exec -a name glab mr merge 3",
            "time -p glab mr merge 3",
            "nohup -- glab mr merge 3",
            "A=1 env -u B C=2 glab mr merge 3",
            "if command -- glab mr merge 3",
        ] {
            assert_eq!(program(line).as_deref(), Some("glab"), "{line}");
        }
        // `command -v` only looks the name up: nothing runs.
        for line in [
            "command -v glab mr merge 3",
            "command -V glab",
            "command -pv glab",
        ] {
            assert_eq!(program(line), None, "{line}");
        }
        // A program's own options stay its words.
        assert_eq!(
            command_words(&["git".into(), "-C".into(), "x".into()], true).len(),
            3
        );
    }

    #[test]
    fn a_backquoted_command_is_kept_and_a_single_quoted_backtick_is_not() {
        let line = shell_line(
            "echo `rm -rf \\`x\\` build` \"$(date) `whoami`\" 'say `hi`'",
            Syntax::Posix,
        );
        assert_eq!(line.backquoted, ["rm -rf `x` build", "whoami"]);
        assert_eq!(line.substitutions, [(false, "date".to_owned())]);
        assert!(
            shell_line("echo `unclosed", Syntax::Posix)
                .backquoted
                .is_empty()
        );
    }

    /// Only an `&` that lets a command go counts: not `&&`, a redirection, a
    /// quoted one, or PowerShell's call operator.
    #[test]
    fn an_ampersand_that_lets_a_command_go_is_told_from_the_others() {
        for (text, syntax, background) in [
            ("nohup make > log 2>&1 &", Syntax::Posix, true),
            ("(sleep 9 &) ; ls", Syntax::Posix, true),
            ("make &> log && echo 'a & b' |& cat", Syntax::Posix, false),
            ("make &", Syntax::PowerShell, true),
            ("& make && ls", Syntax::PowerShell, false),
            ("cd x; start-process make", Syntax::PowerShell, true),
            ("Start-Service x", Syntax::PowerShell, false),
        ] {
            assert_eq!(shell_line(text, syntax).background, background, "{text}");
        }
    }

    #[test]
    fn each_command_keeps_how_it_follows_the_last_and_the_subshells_it_runs_in() {
        let line = shell_line(
            "cd /a && (cd /b; ls) || rm x | wc -l\nf() { cd /c; }\nwhile true; do cd ..; done",
            Syntax::Posix,
        );
        assert_eq!(
            line.joins,
            [
                Join::List,
                Join::And,
                Join::List,
                Join::Or,
                Join::Pipe,
                Join::List,
                Join::List,
                Join::List,
                Join::List,
                Join::List,
                Join::List,
            ]
        );
        let outside: Vec<usize> = Vec::new();
        assert_eq!(line.scopes[..3], [outside.clone(), vec![1], vec![1]]);
        assert!(line.scopes[3..].iter().all(Vec::is_empty));
        // `f`'s body and the loop's body.
        assert_eq!(
            line.bodies,
            [
                false, false, false, false, false, false, true, false, false, true, false
            ]
        );
        assert!(line.functions);
        assert!(!shell_line("cd /a && ls", Syntax::Posix).functions);
    }

    #[test]
    fn a_heredoc_body_substitutes_only_when_its_end_word_is_unquoted() {
        let line = shell_line(
            "cat <<EOF\n$(date) `whoami` \\$(not)\nEOF\ncat <<'EOF'\n$(kept)\nEOF\n",
            Syntax::Posix,
        );
        assert_eq!(line.substitutions, [(false, "date".to_owned())]);
        assert_eq!(line.backquoted, ["whoami"]);
    }

    #[test]
    fn a_redirection_that_writes_keeps_its_target_apart_from_one_that_reads() {
        let line = shell_line(
            "cat < in.txt > out.txt 2>> log; echo x &> both; sort <> rw; echo y >| forced 2>&1",
            Syntax::Posix,
        );
        assert_eq!(
            line.writes,
            [
                (0, "out.txt".to_owned()),
                (0, "log".to_owned()),
                (1, "both".to_owned()),
                (2, "rw".to_owned()),
                (3, "forced".to_owned()),
            ]
        );
        assert_eq!(line.targets.len(), 6);
        assert!(
            shell_line("cat <<< text < in", Syntax::Posix)
                .writes
                .is_empty()
        );
    }

    /// bash, zsh and sh write the file `>&` names when it is no descriptor.
    #[test]
    fn a_file_after_a_descriptor_redirection_is_written() {
        // Each writes a file in zsh 5.9; bash refuses some, and reads the
        // `!` of a zsh clobber form as the file's name.
        for (line, written) in [
            ("echo x >& out", &["out"][..]),
            ("echo x 1>& out", &["out"]),
            ("echo x 3>& out", &["out"]),
            ("echo x >&out", &["out"]),
            ("echo x >&! out", &["!", "out"]),
            ("echo x >&| out", &["out"]),
            ("echo x >& \"$HOME/.zshenv\"", &["$HOME/.zshenv"]),
            ("echo x >& $x", &["$x"]),
            ("echo x >&$x", &["$x"]),
            ("echo x >&2-", &["2-"]),
            ("echo x 3>&4-", &["4-"]),
            ("echo x >>& out", &["out"]),
            ("echo x >>&! out", &["!", "out"]),
            ("echo x >>&| out", &["out"]),
            ("echo x &>| out", &["out"]),
            ("echo x &>! out", &["!", "out"]),
            ("echo x &>>! out", &["!", "out"]),
            ("echo x &>>| out", &["out"]),
            ("echo x >>| out", &["out"]),
            ("echo x >>! out", &["!", "out"]),
            ("echo x >! out", &["!", "out"]),
            ("echo x >| out", &["out"]),
            ("echo x 2>&1-", &["1-"]),
        ] {
            let read = shell_line(line, Syntax::Posix);
            let names: Vec<&str> = read.writes.iter().map(|(_, file)| file.as_str()).collect();
            assert_eq!(names, written, "{line}");
            assert_eq!(read.commands.len(), 1, "{line}");
        }
        // The `&` of `>>&` is the redirection's, not a background job's.
        let read = shell_line("hide ps; echo x >>& tr", Syntax::Posix);
        assert_eq!(read.commands.len(), 2);
        assert_eq!(read.writes, [(1, "tr".to_owned())]);
        for line in [
            "echo x 2>&1",
            "echo x >&2",
            "echo x 2>&-",
            "echo x >&-",
            "cat <&3",
        ] {
            let read = shell_line(line, Syntax::Posix);
            assert!(read.writes.is_empty(), "{line}");
            assert!(read.targets.is_empty(), "{line}");
        }
    }

    /// A redirection with no word after it, which every POSIX shell refuses,
    /// is marked, and its commands are read as before for the hooks.
    #[test]
    fn a_redirection_with_no_word_after_it_is_marked_and_its_commands_kept() {
        for line in [
            "echo x >",
            "echo x >> &",
            "echo x 2>",
            "cat <",
            "cat <<<",
            "cat <<",
            "echo x &>",
            "echo x > ; hide ps",
            "echo x >> && hide ps",
            "echo x > | hide ps",
            "echo x > 2>&1",
            "echo x > >& out",
            "hide ps; echo x >&",
        ] {
            assert!(shell_line(line, Syntax::Posix).missing_target, "{line}");
        }
        let read = shell_line("git push --force > ; hide ps", Syntax::Posix);
        assert_eq!(
            read.commands,
            [vec!["git", "push", "--force"], vec!["hide", "ps"]]
        );
        for line in [
            "echo x > out",
            "echo x 2>&1",
            "cat <<'EOF'\nhi\nEOF",
            "cat <<< hi",
        ] {
            assert!(!shell_line(line, Syntax::Posix).missing_target, "{line}");
        }
    }

    fn words(line: &str, syntax: Syntax) -> Vec<Vec<String>> {
        simple_commands(line, syntax)
    }

    /// A line's commands, each as its words.
    type Commands<'a> = &'a [&'a [&'a str]];

    fn owned(commands: Commands) -> Vec<Vec<String>> {
        commands
            .iter()
            .map(|command| command.iter().map(|word| (*word).to_owned()).collect())
            .collect()
    }

    /// One line, two shells: the words each reads, from each shell's own
    /// quoting and escaping rules (POSIX: Shell Command Language 2.2;
    /// PowerShell: about_Quoting_Rules, about_Special_Characters,
    /// about_Parsing, about_Comments, about_Pipeline_Chain_Operators).
    #[test]
    fn the_same_line_reads_as_the_shell_that_runs_it_reads_it() {
        let table: &[(&str, Commands, Commands)] = &[
            (
                r"ii .\out.png",
                &[&["ii", ".out.png"]],
                &[&["ii", r".\out.png"]],
            ),
            (
                r"Start-Process .\report.html",
                &[&["Start-Process", ".report.html"]],
                &[&["Start-Process", r".\report.html"]],
            ),
            (
                r"Invoke-Item 'C:\a b\x.png'",
                &[&["Invoke-Item", r"C:\a b\x.png"]],
                &[&["Invoke-Item", r"C:\a b\x.png"]],
            ),
            (
                r#"Invoke-Item "C:\a b\x.png""#,
                &[&["Invoke-Item", r"C:\a b\x.png"]],
                &[&["Invoke-Item", r"C:\a b\x.png"]],
            ),
            // A backslash escapes in POSIX; a backtick escapes in PowerShell.
            (r"echo a\ b", &[&["echo", "a b"]], &[&["echo", r"a\", "b"]]),
            // A backtick opens a POSIX substitution, here never closed.
            ("echo a` b", &[], &[&["echo", "a b"]]),
            // A quote inside single quotes: POSIX ends and reopens, PowerShell doubles.
            ("echo 'it''s'", &[&["echo", "its"]], &[&["echo", "it's"]]),
            (
                "echo \u{2018}it\u{2019}\u{2019}s\u{2019}",
                &[&["echo", "\u{2018}it\u{2019}\u{2019}s\u{2019}"]],
                &[&["echo", "it\u{2019}s"]],
            ),
            (
                r#"echo "say ""hi"" `$x""#,
                &[],
                &[&["echo", r#"say "hi" $x"#]],
            ),
            // Separators.
            (
                "a; b && c || d | e",
                &[&["a"], &["b"], &["c"], &["d"], &["e"]],
                &[&["a"], &["b"], &["c"], &["d"], &["e"]],
            ),
            // `&` before a command is PowerShell's call operator.
            (
                r"& 'C:\Program Files\x.exe' run",
                &[&[r"C:\Program Files\x.exe", "run"]],
                &[&[r"C:\Program Files\x.exe", "run"]],
            ),
            (
                "start x.html &",
                &[&["start", "x.html"]],
                &[&["start", "x.html"]],
            ),
            ("ls # ii x.png", &[&["ls"]], &[&["ls"]]),
            (
                r"ii $(Join-Path $env:TEMP x.png)",
                &[&["ii", "$(Join-Path $env:TEMP x.png)"]],
                &[&["ii", "$(Join-Path $env:TEMP x.png)"]],
            ),
            // Redirections name their file apart from the words.
            (r"ls > .\out.txt 2>&1", &[&["ls"]], &[&["ls"]]),
        ];
        // PowerShell's own forms.
        let powershell_only: &[(&str, Commands)] = &[
            // A statement's condition and its block are commands of their own.
            (
                r"if (Test-Path x) { ii .\a.png } else { echo no }",
                &[&["Test-Path", "x"], &["ii", r".\a.png"], &["echo", "no"]],
            ),
            ("<# ii x.png #> ls", &[&["ls"]]),
            (r"ii ${env:TEMP}\x.png", &[&["ii", r"${env:TEMP}\x.png"]]),
            // A here-string is one word, its lines no commands.
            (
                "Set-Content a.txt @'\nii x.png; rm y\n'@",
                &[&["Set-Content", "a.txt", "ii x.png; rm y"]],
            ),
            (
                "ii x.png `\n  -Verb open",
                &[&["ii", "x.png", "-Verb", "open"]],
            ),
            // A backtick before a Windows line end continues the line too.
            (
                "Start-Process `\r\n .\\x.html",
                &[&["Start-Process", r".\x.html"]],
            ),
            (
                "try { ii .\\a.png } catch { echo no } finally { ls }",
                &[&["ii", r".\a.png"], &["echo", "no"], &["ls"]],
            ),
            (
                "foreach ($f in $files) { ii $f }",
                &[&["$f", "in", "$files"], &["ii", "$f"]],
            ),
            (
                "Set-Content a.txt @\"\r\nii x.png; rm y\r\n\"@",
                &[&["Set-Content", "a.txt", "ii x.png; rm y"]],
            ),
            // An assignment runs the command after it.
            ("$r = git push --force", &[&["git", "push", "--force"]]),
            ("$r=git push", &[&["git", "push"]]),
            ("$a = $b += git commit", &[&["git", "commit"]]),
            ("${my r} = git push", &[&["git", "push"]]),
            ("$env:X = 1", &[&["1"]]),
            ("$r = (git push)", &[&["git", "push"]]),
            ("$r =git push --force", &[&["git", "push", "--force"]]),
            ("[string]$r = git push", &[&["git", "push"]]),
            ("[int[]]$r=git push", &[&["git", "push"]]),
            ("$a, $b = git push", &[&["git", "push"]]),
            ("$a,$b=git push", &[&["git", "push"]]),
            ("[int]$a , $b = git push", &[&["git", "push"]]),
            ("[int] $r = git push", &[&["git", "push"]]),
            ("$r.x = git push", &[&["git", "push"]]),
            ("$h['k'] = git push", &[&["git", "push"]]),
            ("$h['a=b'] += git push", &[&["git", "push"]]),
            // A comparison, a static call and a variable alone run as written.
            ("$r == 1", &[&["$r", "==", "1"]]),
            ("$r -eq 1", &[&["$r", "-eq", "1"]]),
            ("$a, $b", &[&["$a,", "$b"]]),
            ("[IO.File]::Exists('x')", &[&["[IO.File]::Exists"], &["x"]]),
            ("$r", &[&["$r"]]),
            // PowerShell reads the typographic double quotes as `\"`.
            (
                "ii \u{201C}C:\\a b\\x.png\u{201D}",
                &[&["ii", r"C:\a b\x.png"]],
            ),
            (
                "echo \u{201E}say \u{201D}\u{201D}hi\u{201C}\u{201C}\u{201D}",
                &[&["echo", "say \u{201D}hi\u{201C}"]],
            ),
        ];
        for (line, posix, powershell) in table {
            assert_eq!(
                words(line, Syntax::Posix),
                owned(posix),
                "{line:?} in POSIX"
            );
            assert_eq!(
                words(line, Syntax::PowerShell),
                owned(powershell),
                "{line:?} in PowerShell"
            );
        }
        for (line, powershell) in powershell_only {
            assert_eq!(
                words(line, Syntax::PowerShell),
                owned(powershell),
                "{line:?} in PowerShell"
            );
        }
    }

    #[test]
    fn a_word_names_its_path_and_its_program_as_the_shell_reads_them() {
        let ps = Syntax::PowerShell;
        for (word, path) in [
            (r".\.env", "./.env"),
            (r"C:\repo\.env", "C:/repo/.env"),
            (r"~\.ssh\id", "~/.ssh/id"),
            ("src/a.rs", "src/a.rs"),
        ] {
            assert_eq!(ps.path_word(word), path, "{word}");
        }
        assert_eq!(Syntax::Posix.path_word(r"a\b"), r"a\b");
        for (word, posix, powershell) in [
            ("git", "git", "git"),
            ("Git.EXE", "Git", "git"),
            (r"C:\Program Files\Git\cmd\git.exe", "git", "git"),
            ("/usr/bin/gh", "gh", "gh"),
            ("Set-Location", "Set-Location", "set-location"),
        ] {
            assert_eq!(Syntax::Posix.program(word), posix, "{word}");
            assert_eq!(ps.program(word), powershell, "{word}");
        }
        for (program, bare) in [("cd", BareFolder::Home), ("pushd", BareFolder::Stays)] {
            assert_eq!(Syntax::Posix.changes_folder(program), Some(bare));
            assert_eq!(ps.changes_folder(program), Some(bare));
        }
        for (program, bare) in [
            ("set-location", BareFolder::Home),
            ("sl", BareFolder::Home),
            ("chdir", BareFolder::Home),
            ("push-location", BareFolder::Stays),
        ] {
            assert_eq!(ps.changes_folder(program), Some(bare), "{program}");
            assert_eq!(Syntax::Posix.changes_folder(program), None, "{program}");
        }
        assert_eq!(ps.changes_folder("get-content"), None);
        // The values a word passes: `=` in both shells, `-Name:` and arrays
        // in PowerShell.
        for (word, posix, powershell) in [
            (
                "--env-file=.env",
                &["--env-file=.env", ".env"][..],
                &["--env-file=.env", ".env"][..],
            ),
            (
                r"-LiteralPath:.\.env",
                &[r"-LiteralPath:.\.env"][..],
                &[r"-LiteralPath:.\.env", r".\.env"][..],
            ),
            (
                "a.txt,.env",
                &["a.txt,.env"][..],
                &["a.txt,.env", "a.txt", ".env"][..],
            ),
            ("C:\\x", &["C:\\x"][..], &["C:\\x"][..]),
        ] {
            assert_eq!(Syntax::Posix.path_values(word), posix, "{word}");
            assert_eq!(ps.path_values(word), powershell, "{word}");
        }
    }

    #[test]
    fn a_powershell_line_powershell_refuses_to_parse_reads_as_no_commands() {
        for line in [
            "ii 'x.png",
            r#"ii "x.png"#,
            "ii $(Join-Path a x.png",
            "if ($x) { ii x.png",
            "ii x.png }",
            "ii (x.png",
            "ii x.png)",
            "Set-Content a @'\nii x.png",
            "<# ii x.png",
            "ii ${env:TEMP",
            "Get-Content < in.txt",
        ] {
            assert_eq!(
                words(line, Syntax::PowerShell),
                Vec::<Vec<String>>::new(),
                "{line:?}"
            );
        }
    }

    #[test]
    fn a_powershell_line_keeps_how_its_commands_run() {
        let line = shell_line(
            "a && b || c | d\nif (e) { f }\nfunction g { h }\nls > .\\o.txt 2>> e.log *> all; $(k)",
            Syntax::PowerShell,
        );
        assert_eq!(
            line.commands
                .iter()
                .map(|words| words[0].as_str())
                .collect::<Vec<_>>(),
            ["a", "b", "c", "d", "e", "f", "function", "h", "ls", "$(k)"]
        );
        assert_eq!(
            line.joins,
            [
                Join::List,
                Join::And,
                Join::Or,
                Join::Pipe,
                Join::List,
                Join::List,
                Join::List,
                Join::List,
                Join::List,
                Join::List,
            ]
        );
        assert_eq!(
            line.conditional,
            [
                false, true, true, true, false, true, false, true, false, false
            ]
        );
        assert_eq!(
            line.bodies,
            [
                false, false, false, false, false, true, false, true, false, false
            ]
        );
        assert!(line.fallback && line.functions);
        assert!(line.scopes.iter().all(Vec::is_empty));
        assert!(line.backquoted.is_empty());
        assert_eq!(
            line.writes,
            [
                (8, r".\o.txt".to_owned()),
                (8, "e.log".to_owned()),
                (8, "all".to_owned()),
            ]
        );
        assert_eq!(line.substitutions, [(false, "k".to_owned())]);
    }

    #[test]
    fn a_program_name_names_its_shell() {
        for (name, syntax) in [
            ("pwsh", Some(Syntax::PowerShell)),
            (
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
                Some(Syntax::PowerShell),
            ),
            ("PowerShell.EXE", Some(Syntax::PowerShell)),
            ("/bin/zsh", Some(Syntax::Posix)),
            ("-bash", Some(Syntax::Posix)),
            (r"C:\Program Files\Git\bin\bash.exe", Some(Syntax::Posix)),
            ("cmd.exe", None),
            ("CMD", None),
        ] {
            assert_eq!(Syntax::of_program(name), syntax, "{name}");
        }
    }
}
