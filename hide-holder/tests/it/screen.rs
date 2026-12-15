//! The screen a holder sends (PRD engine-bundle-2-pane-holder D-7, B4):
//! fragments drawn on an xterm of their own, whatever it drew before, show
//! what the program's own output shows on a fresh one (the expected screen
//! comes from xterm, not from the holder), and drawing them answers and
//! reports nothing. Text, colors, attributes and links are compared cell
//! by cell.

use hide_holder_protocol::{ClientMessage, Size};

use crate::support::{Draw, Holder, Home, Script, Shown, draw, fragments_after};

/// What a receiver drew before: the alternate screen, a scroll region,
/// origin mode, line drawing characters, insert mode, colors, a hidden
/// cursor, reverse video and text, at a size of its own. Display state
/// only: the web shell's xterm is never put in an input mode.
const PRIOR: &[u8] = b"\x1b[?1049h\x1b[3;6r\x1b[?6h\x1b(0\x1b[4h\x1b[1;31;44mqqqq\
    \x1b[2;2Hgarbage\x1b[?25l\x1b[?5h\x1b[7m";
const PRIOR_SIZE: (u16, u16) = (40, 12);

/// A screen with styles, wide and combined characters, a hyperlink, a
/// moved cursor and a cursor shape, which also turns on the input modes and
/// asks questions a fragment must carry neither of.
fn first_screen() -> Vec<u8> {
    [
        "\x1b[H\x1b[2J",
        "\x1b[1;32mgreen bold\x1b[0m plain \x1b[38;2;10;20;30mrgb\x1b[0m\r\n",
        "wide: \u{4e2d}\u{6587} done, combined: e\u{301}\u{1f600} after\r\n",
        "\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\ after\r\n",
        "\x1b[4:3mcurly\x1b[0m \x1b[9mstrike\x1b[0m \x1b[7minverse\x1b[0m\r\n",
        "\x1b[2mdim\x1b[0m \x1b[3mitalic\x1b[0m \x1b[5mblink\x1b[0m \x1b[53mover\x1b[0m ",
        "\x1b[4:2mdouble\x1b[0m \x1b[8mhidden\x1b[0m \x1b[38;5;123;48;2;200;100;50mmixed",
        "\x1b[7m reversed\x1b[0m\r\n",
        "\x1b[?1000h\x1b[?1006h\x1b[?2004h\x1b[?1004h\x1b[>1u\x1b[6n\x1b[c",
        "\x1b[5 q",
        "\x1b[10;5Hmarker-one",
    ]
    .concat()
    .into_bytes()
}

fn reference(steps: Vec<Draw>) -> (u16, u16, Vec<Draw>) {
    (80, 24, steps)
}

fn assert_same(candidate: &Shown, expected: &Shown, what: &str) {
    assert_eq!(candidate.lines, expected.lines, "{what}: the text differs");
    assert_eq!(
        candidate.cursor, expected.cursor,
        "{what}: the cursor differs"
    );
    assert_eq!(
        candidate.cursor_visible, expected.cursor_visible,
        "{what}: the cursor's visibility differs"
    );
    assert_eq!(
        candidate.styles, expected.styles,
        "{what}: the colors, attributes or links differ"
    );
    assert!(
        candidate.data.is_empty(),
        "{what}: drawing the screen answered {:?}",
        String::from_utf8_lossy(&candidate.data)
    );
    assert_eq!(
        candidate.mouse, "none",
        "{what}: drawing the screen turned a mouse mode on"
    );
}

#[test]
fn fragments_give_the_programs_screen_whatever_the_receiver_drew_before() {
    let home = Home::new();
    let script = Script::new(&home, vec![first_screen()]);
    let holder = script.start(&home);
    let mut connection = holder.open();
    let drawn = connection.wait_for_drawn("marker-one");
    let fragments = &connection.fragments[..drawn];

    assert!(
        fragments[0].full && fragments[0].seq == 0,
        "{:?}",
        fragments[0]
    );
    for pair in fragments.windows(2) {
        assert!(!pair[1].full, "a second full fragment without a redraw");
        assert_eq!(
            (pair[1].epoch, pair[1].seq),
            (pair[0].epoch, pair[0].seq + 1)
        );
    }
    let shown = draw(&[
        reference(vec![Draw::Bytes(first_screen())]),
        fragments_after(b"", (80, 24), fragments),
        fragments_after(PRIOR, PRIOR_SIZE, fragments),
    ]);
    assert_same(&shown[1], &shown[0], "on a fresh xterm");
    assert_same(&shown[2], &shown[0], "on an xterm that drew before");
    assert_eq!(
        shown[2].cursor_shape, shown[0].cursor_shape,
        "the program's cursor shape"
    );
    // The program turned the input modes on for itself, not for the receiver.
    assert_eq!(shown[0].mouse, "vt200");
}

#[test]
fn the_alternate_screen_and_back_and_a_redraw_after_lost_fragments_give_the_same_screen() {
    let home = Home::new();
    let script = Script::new(
        &home,
        vec![
            b"\x1b[H\x1b[2Jprimary text\r\nsecond line marker-a".to_vec(),
            b"\x1b[?1049h\x1b[H\x1b[2J\x1b[3;3Halternate text\x1b[5;1Hmarker-b".to_vec(),
            b"\x1b[?1049l\x1b[?25lmarker-c".to_vec(),
        ],
    );
    let holder = script.start(&home);
    let mut connection = holder.open();
    let mut sent = Vec::new();
    for (step, marker) in ["marker-a", "marker-b", "marker-c"].into_iter().enumerate() {
        if step > 0 {
            script.go(step);
        }
        sent.extend_from_slice(&script.steps[step]);
        let drawn = connection.wait_for_drawn(marker);
        let fragments = connection.fragments[..drawn].to_vec();
        let shown = draw(&[
            reference(vec![Draw::Bytes(sent.clone())]),
            fragments_after(PRIOR, PRIOR_SIZE, &fragments),
        ]);
        assert_same(&shown[1], &shown[0], marker);
    }

    // A receiver that lost every fragment after the first asks for a redraw:
    // the full fragment alone puts it right, in an epoch of its own.
    let first = connection.fragments[0].clone();
    let answered = connection.redraw();
    let full = &connection.fragments[answered - 1];
    assert!(
        full.full && full.seq == 0 && full.epoch > first.epoch,
        "{full:?}"
    );
    let shown = draw(&[
        reference(vec![Draw::Bytes(sent.clone())]),
        fragments_after(PRIOR, PRIOR_SIZE, &[first, full.clone()]),
    ]);
    assert_same(&shown[1], &shown[0], "after lost fragments and a redraw");
}

#[test]
fn a_resize_and_a_takeover_during_synchronized_output_give_the_same_screen() {
    let home = Home::new();
    let script = Script::new(
        &home,
        vec![
            b"\x1b[H\x1b[2Jbefore the resize marker-r0".to_vec(),
            // A program redraws after a resize; this one inside synchronized
            // output it ends in a later step.
            b"\x1b[?2026h\x1b[H\x1b[2Jhalf drawn".to_vec(),
            b"\x1b[3;90Hfar right\x1b[?2026l\x1b[30;1Hmarker-r1".to_vec(),
        ],
    );
    let holder = script.start(&home);
    let mut first = holder.open();
    first.wait_for_drawn("marker-r0");
    first
        .send(ClientMessage::Resize(Size {
            rows: 30,
            cols: 100,
        }))
        .unwrap();
    crate::support::wait_until("a fragment of the new size", || {
        first.drain();
        first.fragments.iter().any(|fragment| {
            fragment.size
                == Size {
                    rows: 30,
                    cols: 100,
                }
        })
    });
    script.go(1);
    // Taken over while the program holds its output: the new connection's
    // first screen is full and, once the program ends its synchronized
    // output, the same as the program's.
    crate::support::wait_until("the half-drawn screen to be parsed", || {
        holder.read(10).0.contains("half drawn")
    });
    let mut second = holder.open();
    script.go(2);
    let drawn = second.wait_for_drawn("marker-r1");
    let fragments = second.fragments[..drawn].to_vec();
    assert!(fragments[0].full, "{:?}", fragments[0]);
    // Whether the first screen waited for the end of the synchronized
    // output depends on how long this took against the holder's bound, so
    // the wait itself is the pane's unit test, on instants it is given.
    let mut sent = vec![Draw::Bytes(script.steps[0].clone())];
    sent.push(Draw::Resize {
        cols: 100,
        rows: 30,
    });
    sent.push(Draw::Bytes(script.steps[1].clone()));
    sent.push(Draw::Bytes(script.steps[2].clone()));
    let shown = draw(&[
        reference(sent),
        fragments_after(PRIOR, PRIOR_SIZE, &fragments),
    ]);
    assert_same(&shown[1], &shown[0], "after a resize and a takeover");
}

/// A character newer than the receiver's width table: libghostty, like the
/// program that wrote it, counts U+1FAE0 (Unicode 14) as two columns, while
/// the web shell's xterm (the grapheme addon's table) counts one. The holder
/// places every cell where the program put it, so what follows stays in the
/// program's column and the receiver draws the glyph in the first of the two.
#[test]
fn text_after_a_character_newer_than_the_receivers_table_stays_where_the_program_put_it() {
    let home = Home::new();
    let script = Script::new(
        &home,
        vec!["\x1b[H\x1b[2Ja\u{1fae0}b marker-e".as_bytes().to_vec()],
    );
    let holder = script.start(&home);
    let mut connection = holder.open();
    let drawn = connection.wait_for_drawn("marker-e");
    let shown = draw(&[fragments_after(
        PRIOR,
        PRIOR_SIZE,
        &connection.fragments[..drawn],
    )]);
    // `a` in column 0, the character in 1 and 2, `b` in 3.
    assert_eq!(shown[0].lines[0], "a\u{1fae0} b marker-e");
    assert_eq!(shown[0].cursor, (13, 0));
}

/// Emoji clusters (with-hide/hide#3900): libghostty clusters graphemes
/// (mode 2027) unless the program turns that off, and so does the program
/// that asks, counting U+1F5D1 with U+FE0F, a ZWJ family, a skin tone and a
/// keycap as two columns each. The receiver, told so by the holder's view,
/// measures a cluster the same way and shows the program's line, and the
/// holder's own read, each cluster in two columns and what follows it where
/// the program put it.
#[test]
fn an_emoji_cluster_takes_the_two_columns_the_program_gave_it() {
    let home = Home::new();
    let line = "a\u{1f5d1}\u{fe0f} b \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} c \
        \u{1f44d}\u{1f3fd} d 1\u{fe0f}\u{20e3} marker-g";
    let script = Script::new(&home, vec![format!("\x1b[H\x1b[2J{line}").into_bytes()]);
    let holder = script.start(&home);
    let mut connection = holder.open();
    let drawn = connection.wait_for_drawn("marker-g");
    let shown = draw(&[
        reference(vec![Draw::Bytes(script.steps[0].clone())]),
        fragments_after(PRIOR, PRIOR_SIZE, &connection.fragments[..drawn]),
    ]);
    assert_same(&shown[1], &shown[0], "emoji clusters");
    assert_eq!(shown[1].lines[0], line);
    assert_eq!(holder_line(&holder, "marker-g"), line);
    // `a`, four clusters of two columns and 18 more of text.
    assert_eq!(shown[1].cursor, (27, 0));
}

/// The same clusters after the program turned grapheme clustering off
/// (`CSI ? 2027 l`): libghostty measures them code point by code point,
/// U+1F5D1 with U+FE0F in one column, a ZWJ family in three characters of
/// two and a skin tone in two, and the receiver, told so by the holder's
/// view, draws the holder's read, where measuring by cluster would draw a
/// character wider than its cell and lose it to the next. On Windows the
/// program's request reaches ConPTY first, so there only the holder's read
/// is the expected screen.
#[test]
fn an_emoji_cluster_takes_its_code_points_columns_once_the_program_turns_clustering_off() {
    let home = Home::new();
    let line = "a\u{1f5d1}\u{fe0f} b \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} c \
        \u{1f44d}\u{1f3fd} marker-o";
    let script = Script::new(
        &home,
        vec![format!("\x1b[?2027l\x1b[H\x1b[2J{line}").into_bytes()],
    );
    let holder = script.start(&home);
    let mut connection = holder.open();
    let drawn = connection.wait_for_drawn("marker-o");
    let shown = draw(&[fragments_after(
        PRIOR,
        PRIOR_SIZE,
        &connection.fragments[..drawn],
    )]);
    assert_eq!(shown[0].lines[0], holder_line(&holder, "marker-o"));
    if !cfg!(windows) {
        assert_eq!(shown[0].lines[0], line);
        // `a`, U+1F5D1 in one column, ` b `, six for the family, ` c `, four
        // for the skin tone and ` marker-o`.
        assert_eq!(shown[0].cursor, (27, 0));
    }
}

/// The line of the holder's own read, a path apart from its fragments, that
/// holds `marker`.
fn holder_line(holder: &Holder, marker: &str) -> String {
    let (text, _) = holder.read(24);
    text.lines()
        .find(|line| line.contains(marker))
        .unwrap_or_else(|| panic!("the holder's read holds no {marker:?}: {text:?}"))
        .to_owned()
}

/// Which rows a fragment's wrap sequence (`ESC ] 7719 ; cols ; rows ; hex
/// ESC \`) says soft-wrap, decoded the way the web shell reads it; None
/// when the fragment says nothing of wraps.
fn wrapped_rows(fragment: &hide_holder_protocol::Fragment) -> Option<Vec<u16>> {
    said_rows(fragment, 7719)
}

/// The rows a private row-bits OSC (`7719` soft wraps, `7720` link ends) in
/// `fragment` names, or None when it carries none.
fn said_rows(fragment: &hide_holder_protocol::Fragment, osc: u16) -> Option<Vec<u16>> {
    let text = String::from_utf8_lossy(&fragment.bytes);
    let opening = format!("\x1b]{osc};");
    let start = text.find(&opening)? + opening.len();
    let body = &text[start..start + text[start..].find("\x1b\\").unwrap()];
    let mut fields = body.split(';');
    let size = (fields.next().unwrap(), fields.next().unwrap());
    assert_eq!(
        size,
        (
            fragment.size.cols.to_string().as_str(),
            fragment.size.rows.to_string().as_str()
        )
    );
    let mut rows = Vec::new();
    for (digit, hex) in fields.next().unwrap().chars().enumerate() {
        let bits = hex.to_digit(16).unwrap();
        for bit in 0..4 {
            if bits & (1 << bit) != 0 {
                rows.push((digit * 4 + bit) as u16);
            }
        }
    }
    Some(rows)
}

/// with-hide/hide-private#591: a URL a program marked (OSC 8) that fills
/// its row, followed by a word on the next line, is said to end at the
/// row's edge, while one an agent broke across rows itself, each piece
/// marked with the whole address as Claude Code marks it, runs on; on every
/// system, so on Windows the marks pass through ConPTY first.
#[test]
fn a_marked_link_that_fills_its_row_is_said_to_end_there() {
    let home = Home::new();
    // The holder starts at 80 columns.
    let full = format!("https://example.com/{}", "x".repeat(60));
    let broken = format!("https://example.com/{}", "y".repeat(90));
    let link = |url: &str, text: &str| format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\");
    let screen = format!(
        "\x1b[H\x1b[2J{}\r\nnextword\r\n{}\r\n{}\r\nlink-marker",
        link(&full, &full),
        link(&broken, &broken[..80]),
        link(&broken, &broken[80..])
    );
    let script = Script::new(&home, vec![screen.into_bytes()]);
    let holder = script.start(&home);
    let mut connection = holder.open();
    let drawn = connection.wait_for_drawn("link-marker");
    let shown = draw(&[
        reference(vec![Draw::Bytes(script.steps[0].clone())]),
        fragments_after(b"", (80, 24), &connection.fragments[..drawn]),
    ]);
    assert_same(&shown[1], &shown[0], "marked links");
    let answered = connection.redraw();
    let full_screen = &connection.fragments[answered - 1];
    assert_eq!(full_screen.size.cols, 80);
    assert_eq!(said_rows(full_screen, 7720), Some(vec![0]));
}

/// with-hide/hide-private#312: a line that fills the width and ends with a
/// line break is not a wrap, while a longer one the terminal carried onto
/// the next row is. On Windows ConPTY draws the screen again for the holder
/// and places a wrapped line's rows itself, without reliably leaving a soft
/// wrap, so the holder says nothing of wraps, leaving the screen its last-column rule.
#[test]
fn a_full_screen_says_which_rows_the_programs_text_ran_past() {
    let home = Home::new();
    // The holder starts at 80 columns.
    let full = "u".repeat(80);
    let long = "w".repeat(100);
    let script = Script::new(
        &home,
        vec![format!("\x1b[H\x1b[2J{full}\r\nword after\r\n{long}\r\nwrap-marker").into_bytes()],
    );
    let holder = script.start(&home);
    let mut connection = holder.open();
    connection.wait_for_drawn("wrap-marker");
    let answered = connection.redraw();
    let full_screen = &connection.fragments[answered - 1];
    assert_eq!(full_screen.size.cols, 80);
    if cfg!(windows) {
        assert_eq!(wrapped_rows(full_screen), None);
    } else {
        assert_eq!(wrapped_rows(full_screen), Some(vec![2]));
    }
}
