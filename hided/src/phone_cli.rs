//! `hide phone`: the phones paired with this computer (PRD device-connect-iroh
//! D-70, B61), for a computer with no window to open Settings › Devices in.
//!
//! `pair` draws the pairing QR in this terminal and waits until a phone
//! scans it. It draws only on a terminal a person reads, never prints the
//! link the QR holds, and asks for a bigger window when the QR would not fit.
//! `list`, `rename` and `remove` read and change the paired phones; a program in a Hide
//! pane may run them, and only a terminal outside the panes pairs (D-53).
//! This machine's own daemon answers each ask (`mobile::command`).

use std::io::{IsTerminal, Write as _};
use std::time::Duration;

use serde_json::{Value, json};

use hide_core::InterfaceLanguage;

use crate::env::Env;
use crate::mobile::command::next_action;

pub const USAGE: &str = "hide phone pair\nhide phone list [--json]\nhide phone rename <phone> <name> [--json]\nhide phone remove <phone> [--json]";

/// How often `pair` asks whether a phone has scanned the code.
const POLL: Duration = Duration::from_secs(1);
/// Light modules around the code. The standard asks for four; two keep the
/// picture inside a smaller window, and a phone's camera reads it, since the
/// light comes from the picture itself and not from the terminal's colours.
const QUIET: i32 = 2;
/// Lines `pair` prints around the code.
const AROUND: usize = 3;

#[derive(Debug, Eq, PartialEq)]
pub enum Verb {
    Pair,
    List,
    /// A phone by its id or its name.
    Remove(String),
    /// A phone by its id or its name, and the name to show it under; an
    /// empty name takes it back to the one it was paired under.
    Rename {
        phone: String,
        name: String,
    },
}

#[derive(Debug, Eq, PartialEq)]
pub struct PhoneCli {
    pub verb: Verb,
    pub json: bool,
}

pub fn parse<'a>(args: impl Iterator<Item = &'a String>) -> Result<PhoneCli, String> {
    let mut args = args;
    let verb = args.next().map(String::as_str);
    let mut json = false;
    let mut words = Vec::new();
    // `rename` takes a phone and a name, `remove` a phone.
    let takes = match verb {
        Some("rename") => 2,
        Some("remove") => 1,
        _ => 0,
    };
    for arg in args {
        match arg.as_str() {
            // `pair` answers a person at a terminal only.
            "--json" if !json && verb != Some("pair") => json = true,
            // The name may be empty, which takes the phone back to its own.
            value
                if words.len() < takes
                    && (!value.is_empty() || words.len() == 1)
                    && value.len() <= 256
                    && !value.starts_with('-')
                    && !value.chars().any(char::is_control) =>
            {
                words.push(value.to_owned());
            }
            _ => return Err(USAGE.to_owned()),
        }
    }
    let verb = match (verb, words.as_slice()) {
        (Some("pair"), []) => Verb::Pair,
        (Some("list"), []) => Verb::List,
        (Some("remove"), [phone]) => Verb::Remove(phone.clone()),
        (Some("rename"), [phone, name]) => Verb::Rename {
            phone: phone.clone(),
            name: match name.trim() {
                "" => String::new(),
                _ => hide_core::device_command::device_name(name)
                    .ok_or_else(|| USAGE.to_owned())?
                    .to_owned(),
            },
        },
        _ => return Err(USAGE.to_owned()),
    };
    Ok(PhoneCli { verb, json })
}

/// A refusal, with what the person does about it.
struct Refused {
    code: String,
    message: String,
}

pub fn run(env: &Env, cli: &PhoneCli) -> Result<(), String> {
    match answer(env, cli) {
        Ok((value, lines)) => {
            if cli.json {
                crate::cli_answer::print(&json!({"ok": true, "value": value}));
            } else {
                print!("{lines}");
            }
            Ok(())
        }
        // `pair` answers a person only: its refusal is one line in their
        // language, which the caller prints on stderr.
        Err(Refused { message, .. }) if cli.verb == Verb::Pair => Err(message),
        Err(Refused { code, message }) => {
            crate::cli_answer::print(
                &json!({"ok": false, "error": {"code": code, "message": message}}),
            );
            Err(code)
        }
    }
}

/// The answer and its lines for a person.
fn answer(env: &Env, cli: &PhoneCli) -> Result<(Value, String), Refused> {
    match &cli.verb {
        // `pair` answers a person, so it words every refusal in their
        // language.
        Verb::Pair => pair(env, &Words(language(env))),
        Verb::List => {
            let value = ask(env, json!({"verb": "list"}))?;
            let lines = list_lines(&value, crate::mobile::now_ms());
            Ok((value, lines))
        }
        Verb::Rename { phone, name } => {
            let value = ask(env, json!({"verb": "rename", "phone": phone, "name": name}))?;
            let shown = value["name"].as_str().unwrap_or(phone);
            let lines = format!("{phone} is now shown as {shown} on this computer.\n");
            Ok((value, lines))
        }
        Verb::Remove(phone) => {
            let value = ask(env, json!({"verb": "remove", "phone": phone}))?;
            let name = value["name"].as_str().unwrap_or(phone);
            let lines = format!("Removed {name}: it can no longer connect to this computer.\n");
            Ok((value, lines))
        }
    }
}

/// One ask of this machine's daemon.
fn ask(env: &Env, ask: Value) -> Result<Value, Refused> {
    let mut answer = crate::workspace_cli::phone_ask(env, ask).map_err(|code| Refused {
        message: crate::cli::request_next_action(&code).to_owned(),
        code,
    })?;
    if answer["ok"] == true {
        if let Some(fields) = answer.as_object_mut() {
            fields.remove("ok");
        }
        return Ok(answer);
    }
    let code = answer["reason"].as_str().unwrap_or("phone_unavailable");
    Err(Refused {
        message: answer["next_action"]
            .as_str()
            .unwrap_or_else(|| next_action(code))
            .to_owned(),
        code: code.to_owned(),
    })
}

/// Shows the pairing QR and waits for the phone that scans it, at most as
/// long as the code lives.
#[allow(clippy::disallowed_methods)] // polls a code the daemon spends or ends on its own, bounded by the code's life
fn pair(env: &Env, words: &Words) -> Result<(Value, String), Refused> {
    let refused = |code: &str| Refused {
        code: code.to_owned(),
        message: words
            .refusal(code)
            .map_or_else(|| next_action(code).to_owned(), str::to_owned),
    };
    // The daemon's refusal in the person's language, else in its own words.
    let reworded = |refusal: Refused| Refused {
        message: words
            .refusal(&refusal.code)
            .map_or(refusal.message, str::to_owned),
        code: refusal.code,
    };
    // The daemon refuses a pane again by what the kernel says of the caller.
    if env.pane_id.is_some()
        || crate::access_cli::bot_selected(env).map_err(|code| refused(&code))?
    {
        return Err(refused("phone_pair_from_pane"));
    }
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err(refused("phone_pair_needs_terminal"));
    }
    let window = hide_platform::stdio::stdout_window()
        .and_then(|window| hide_platform::stdio::stdout_escapes().map(|()| window))
        .map_err(|_| refused("phone_pair_needs_terminal"))?;
    let shown = ask(env, json!({"verb": "pair"})).map_err(reworded)?;
    let (Some(link), Some(code_id)) = (shown["qr"].as_str(), shown["code_id"].as_str()) else {
        return Err(refused("phone_unavailable"));
    };
    let end = || {
        let _ = ask(env, json!({"verb": "pair_end", "code_id": code_id}));
    };
    // The relay keeps a link within `hide_relay_protocol::qr::MAX_QR_URL`,
    // which a QR always holds.
    let Some(picture) = qr_lines(link) else {
        end();
        return Err(refused("phone_unavailable"));
    };
    let (columns, rows) = (picture.width, picture.lines.len() + AROUND);
    if usize::from(window.columns) < columns || usize::from(window.rows) < rows {
        end();
        return Err(Refused {
            code: "phone_window_small".to_owned(),
            message: words.window_small(columns, rows),
        });
    }
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", words.scan(shown["name"].as_str()));
    for line in &picture.lines {
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(out, "{}", words.waiting());
    let _ = out.flush();
    drop(out);
    let deadline = std::time::Instant::now()
        + Duration::from_millis(crate::mobile::phones::CODE_TTL_MS)
        + POLL;
    loop {
        if std::time::Instant::now() >= deadline {
            end();
            return Err(refused("phone_pair_ended"));
        }
        std::thread::sleep(POLL);
        let status =
            ask(env, json!({"verb": "pair_status", "code_id": code_id})).map_err(reworded)?;
        match status["state"].as_str() {
            Some("waiting") => {}
            Some("paired") => {
                let phone = status["name"].as_str().unwrap_or_default().to_owned();
                let lines = format!("{}\n", words.connected(&phone));
                return Ok((json!({"name": phone}), lines));
            }
            _ => return Err(refused("phone_pair_ended")),
        }
    }
}

/// The language `pair` words its lines in: the operator's choice in Hide,
/// else this machine's primary language, else English, as every screen
/// resolves it (docs/LOCALIZATION.md). A daemon that does not answer leaves
/// the choice unread, and the refusal that follows says why in that language.
fn language(env: &Env) -> InterfaceLanguage {
    let chosen = ask(env, json!({"verb": "language"}))
        .ok()
        .and_then(|answer| serde_json::from_value(answer["interface_language"].clone()).ok());
    chosen
        .or_else(|| {
            hide_platform::host::primary_language()
                .ok()
                .and_then(|tag| InterfaceLanguage::from_system(&tag))
        })
        .unwrap_or(InterfaceLanguage::English)
}

/// What `pair` says to the person at the terminal, in one language (PRD
/// device-connect-iroh D-70). `hide phone list` and `remove` answer a
/// program as well as a person and stay in English.
struct Words(InterfaceLanguage);

impl Words {
    fn scan(&self, name: Option<&str>) -> String {
        use InterfaceLanguage::*;
        match (self.0, name) {
            (English, Some(name)) => format!("Scan this with your phone's camera, or with Scan QR code in the Hide app, to connect it to {name}."),
            (English, None) => "Scan this with your phone's camera, or with Scan QR code in the Hide app, to connect it to this computer.".to_owned(),
            (Korean, Some(name)) => format!("폰 카메라나 Hide 앱의 [QR 스캔]으로 이 QR을 찍으면 폰이 {name}에 연결돼요."),
            (Korean, None) => "폰 카메라나 Hide 앱의 [QR 스캔]으로 이 QR을 찍으면 폰이 이 컴퓨터에 연결돼요.".to_owned(),
            (Japanese, Some(name)) => format!("スマートフォンのカメラか、Hide アプリの「QRをスキャン」でこのQRを読み取ると、{name} に接続します。"),
            (Japanese, None) => "スマートフォンのカメラか、Hide アプリの「QRをスキャン」でこのQRを読み取ると、このコンピューターに接続します。".to_owned(),
            (SimplifiedChinese, Some(name)) => format!("用手机相机或 Hide 应用中的“扫描二维码”扫描此二维码，即可连接到 {name}。"),
            (SimplifiedChinese, None) => "用手机相机或 Hide 应用中的“扫描二维码”扫描此二维码，即可连接到这台电脑。".to_owned(),
        }
    }

    fn waiting(&self) -> &'static str {
        match self.0 {
            InterfaceLanguage::English => {
                "The code works once, for 5 minutes. Waiting for the phone..."
            }
            InterfaceLanguage::Korean => "이 QR은 5분 동안 한 번 쓸 수 있어요. 폰을 기다리는 중…",
            InterfaceLanguage::Japanese => {
                "このQRは5分間、1回だけ使えます。スマートフォンを待っています…"
            }
            InterfaceLanguage::SimplifiedChinese => {
                "此二维码可使用一次，有效期 5 分钟。正在等待手机…"
            }
        }
    }

    fn connected(&self, phone: &str) -> String {
        match self.0 {
            InterfaceLanguage::English => format!("Connected {phone}. hide phone list shows it."),
            InterfaceLanguage::Korean => {
                format!("폰이 연결됐어요: {phone}. hide phone list에서 볼 수 있어요.")
            }
            InterfaceLanguage::Japanese => {
                format!("スマートフォンが接続しました: {phone}。hide phone list で確認できます。")
            }
            InterfaceLanguage::SimplifiedChinese => {
                format!("手机已连接：{phone}。可用 hide phone list 查看。")
            }
        }
    }

    fn window_small(&self, columns: usize, rows: usize) -> String {
        match self.0 {
            InterfaceLanguage::English => format!(
                "The window is too small for the QR: make it at least {columns} columns wide and {rows} rows tall and run hide phone pair again."
            ),
            InterfaceLanguage::Korean => format!(
                "창이 작아 QR이 잘려요. 창을 가로 {columns}칸, 세로 {rows}줄 이상으로 키운 뒤 hide phone pair를 다시 실행하세요."
            ),
            InterfaceLanguage::Japanese => format!(
                "ウィンドウが小さく、QRが収まりません。横 {columns} 列、縦 {rows} 行以上に広げてから、hide phone pair をもう一度実行してください。"
            ),
            InterfaceLanguage::SimplifiedChinese => format!(
                "窗口太小，放不下二维码。请把窗口调到至少 {columns} 列宽、{rows} 行高，然后重新运行 hide phone pair。"
            ),
        }
    }

    /// Why `pair` stopped, and what the person does about it; `None` for
    /// English and for a code no sentence here names, which keep the English
    /// sentence the daemon or `next_action` gives.
    fn refusal(&self, code: &str) -> Option<&'static str> {
        use InterfaceLanguage::*;
        match (self.0, code) {
            (English, _) => None,
            (Korean, "phone_pair_needs_terminal") => {
                Some("hide phone pair는 사람이 찍을 QR을 그려요. 터미널 창에서 실행하세요.")
            }
            (Korean, "phone_pair_ended") => Some(
                "폰이 찍기 전에 QR이 만료되거나 새 QR로 바뀌었어요. hide phone pair를 다시 실행하세요.",
            ),
            (Korean, "phone_pair_from_pane") => Some(
                "폰 연결은 Hide 터미널 밖에서만 할 수 있어요. Hide 밖의 터미널 창에서 hide phone pair를 실행하세요.",
            ),
            (Korean, "phone_limit") => Some(
                "이 컴퓨터에 폰이 이미 4대 연결돼 있어요. hide phone remove <폰>으로 하나를 먼저 빼세요.",
            ),
            (Korean, "mobile_unreachable" | "phone_unavailable") => Some(
                "이 컴퓨터에서 Hide 중계 서버에 닿지 못했어요. 네트워크를 확인하고 hide phone pair를 다시 실행하세요.",
            ),
            (Korean, "relay_certificate_untrusted") => Some(
                "이 컴퓨터가 Hide 중계 서버의 인증서를 신뢰하지 않아요. 회사 보안 프로그램이 네트워크를 검사하고 있다면 그 회사 인증서가 이 컴퓨터에 신뢰하도록 등록돼 있어야 해요. 담당자에게 확인한 뒤 hide phone pair를 다시 실행하세요.",
            ),
            (Korean, "mobile_failed") => Some(
                "이 컴퓨터에서 모바일을 켜지 못했어요. hide status나 설정 › 기기에서 이유를 볼 수 있어요.",
            ),
            (Japanese, "phone_pair_needs_terminal") => Some(
                "hide phone pair は読み取るためのQRを描きます。ターミナルのウィンドウで実行してください。",
            ),
            (Japanese, "phone_pair_ended") => Some(
                "読み取られる前にQRの期限が切れたか、新しいQRに替わりました。hide phone pair をもう一度実行してください。",
            ),
            (Japanese, "phone_pair_from_pane") => Some(
                "スマートフォンの接続は Hide のターミナルの外でしかできません。Hide の外のターミナルで hide phone pair を実行してください。",
            ),
            (Japanese, "phone_limit") => Some(
                "このコンピューターにはすでに4台のスマートフォンが接続されています。先に hide phone remove <スマートフォン> で1台外してください。",
            ),
            (Japanese, "mobile_unreachable" | "phone_unavailable") => Some(
                "このコンピューターから Hide の中継サーバーに届きませんでした。ネットワークを確認して、hide phone pair をもう一度実行してください。",
            ),
            (Japanese, "relay_certificate_untrusted") => Some(
                "このコンピューターは Hide の中継サーバーの証明書を信頼していません。会社のセキュリティソフトがネットワークを検査している場合は、その会社の証明書をこのコンピューターで信頼する必要があります。管理者に確認してから、hide phone pair をもう一度実行してください。",
            ),
            (Japanese, "mobile_failed") => Some(
                "このコンピューターでモバイルを有効にできませんでした。理由は hide status か 設定 › デバイスで確認できます。",
            ),
            (SimplifiedChinese, "phone_pair_needs_terminal") => {
                Some("hide phone pair 会画出供人扫描的二维码。请在终端窗口中运行。")
            }
            (SimplifiedChinese, "phone_pair_ended") => {
                Some("手机扫描前二维码已过期或被新的二维码替换。请重新运行 hide phone pair。")
            }
            (SimplifiedChinese, "phone_pair_from_pane") => Some(
                "只能在 Hide 的终端之外连接手机。请在 Hide 之外的终端窗口中运行 hide phone pair。",
            ),
            (SimplifiedChinese, "phone_limit") => {
                Some("这台电脑已连接 4 部手机。请先用 hide phone remove <手机> 移除一部。")
            }
            (SimplifiedChinese, "mobile_unreachable" | "phone_unavailable") => {
                Some("这台电脑无法连接 Hide 的中继服务器。请检查网络后重新运行 hide phone pair。")
            }
            (SimplifiedChinese, "relay_certificate_untrusted") => Some(
                "这台电脑不信任 Hide 中继服务器的证书。如果公司的安全软件会检查网络，这台电脑必须信任该公司的证书。请先向管理员确认，然后重新运行 hide phone pair。",
            ),
            (SimplifiedChinese, "mobile_failed") => {
                Some("无法在这台电脑上开启移动端。原因可在 hide status 或 设置 › 设备 中查看。")
            }
            _ => None,
        }
    }
}

/// A QR drawn in a terminal: its lines and how many columns each takes.
struct Picture {
    lines: Vec<String>,
    width: usize,
}

/// The QR of `link` as terminal lines, two module rows to a line: each cell
/// is the upper half block, its foreground the upper module and its
/// background the lower one, in black and white of the picture's own, so it
/// scans the same on a dark terminal as on a light one.
fn qr_lines(link: &str) -> Option<Picture> {
    let qr = qrcodegen::QrCode::encode_text(link, qrcodegen::QrCodeEcc::Low).ok()?;
    let side = qr.size() + 2 * QUIET;
    // Out of the code's own bounds a module is light, which is the quiet zone.
    let dark = |x: i32, y: i32| qr.get_module(x - QUIET, y - QUIET);
    let mut lines = Vec::new();
    for y in (0..side).step_by(2) {
        let mut line = String::new();
        let mut last = None;
        for x in 0..side {
            let cell = (dark(x, y), dark(x, y + 1));
            if last != Some(cell) {
                let (upper, lower) = cell;
                let foreground = if upper { 30 } else { 97 };
                let background = if lower { 40 } else { 107 };
                line.push_str(&format!("\x1b[{foreground};{background}m"));
                last = Some(cell);
            }
            line.push('▀');
        }
        line.push_str("\x1b[0m");
        lines.push(line);
    }
    Some(Picture {
        lines,
        width: usize::try_from(side).ok()?,
    })
}

/// The paired phones, one line each, for a person.
fn list_lines(value: &Value, now_ms: u64) -> String {
    let mut lines = String::new();
    let phones = value["phones"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    if phones.is_empty() {
        lines.push_str("No phone is connected to this computer. hide phone pair adds one.\n");
        return lines;
    }
    for phone in phones {
        let seen = if phone["rescan"] == true {
            // Paired the old Tailscale way, it connects no more (mission-127).
            "scan the QR again: hide phone pair".to_owned()
        } else if phone["connected"] == true {
            match phone["road"].as_str() {
                Some("direct") => "connected now, direct over Tailscale".to_owned(),
                _ => "connected now".to_owned(),
            }
        } else {
            let last = phone["last_seen_ms"].as_u64().unwrap_or(now_ms);
            format!("last seen {}", ago(now_ms.saturating_sub(last)))
        };
        let notifications = match phone["notifications"].as_str() {
            Some("on") => "notifications on",
            Some("off") => "notifications off",
            _ => "notifications not asked",
        };
        lines.push_str(&format!(
            "{}  {seen}  {notifications}  id {}\n",
            phone["name"].as_str().unwrap_or_default(),
            phone["id"].as_str().unwrap_or_default(),
        ));
    }
    lines
}

fn ago(ms: u64) -> String {
    let minutes = ms / 60_000;
    match minutes {
        0 => "just now".to_owned(),
        1..60 => format!("{minutes} min ago"),
        60..1440 => format!("{} h ago", minutes / 60),
        _ => format!("{} days ago", minutes / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(words: &[&str]) -> Result<PhoneCli, String> {
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        parse(words.iter())
    }

    #[test]
    fn reads_each_verb_and_refuses_what_it_does_not_take() {
        assert_eq!(
            parsed(&["remove", "iPhone 2", "--json"]),
            Ok(PhoneCli {
                verb: Verb::Remove("iPhone 2".into()),
                json: true
            })
        );
        assert_eq!(
            parsed(&["list"]),
            Ok(PhoneCli {
                verb: Verb::List,
                json: false
            })
        );
        // The link is never an answer line, so pairing takes no --json.
        assert!(parsed(&["pair", "--json"]).is_err());
        assert!(parsed(&["remove"]).is_err());
        assert!(parsed(&["remove", "-x"]).is_err());
        assert!(parsed(&["remove", "a", "b"]).is_err());
        assert!(parsed(&["list", "extra"]).is_err());
        assert_eq!(
            parsed(&["rename", "iPhone", " 회사 폰 "]).map(|cli| cli.verb),
            Ok(Verb::Rename {
                phone: "iPhone".into(),
                name: "회사 폰".into()
            })
        );
        // An empty name takes the phone back to the one it was paired under.
        assert_eq!(
            parsed(&["rename", "iPhone", ""]).map(|cli| cli.verb),
            Ok(Verb::Rename {
                phone: "iPhone".into(),
                name: String::new()
            })
        );
        assert!(parsed(&["rename", "iPhone"]).is_err());
        assert!(parsed(&["rename", "", "x"]).is_err());
        assert!(parsed(&["rename", "iPhone", &"x".repeat(65)]).is_err());
    }

    /// Reads the drawing back into modules: each cell's foreground is the
    /// upper module and its background the lower one.
    fn modules(picture: &Picture) -> Vec<Vec<bool>> {
        let mut rows = Vec::new();
        for line in &picture.lines {
            let (mut upper, mut lower) = (Vec::new(), Vec::new());
            let mut colours = (false, false);
            let mut rest = line.as_str();
            while let Some(cell) = rest.chars().next() {
                if let Some(escape) = rest.strip_prefix("\x1b[") {
                    let end = escape.find('m').unwrap();
                    let codes: Vec<&str> = escape[..end].split(';').collect();
                    if codes != ["0"] {
                        colours = (codes[0] == "30", codes[1] == "40");
                    }
                    rest = &escape[end + 1..];
                    continue;
                }
                assert_eq!(cell, '▀');
                upper.push(colours.0);
                lower.push(colours.1);
                rest = &rest[cell.len_utf8()..];
            }
            rows.push(upper);
            rows.push(lower);
        }
        rows
    }

    #[test]
    fn the_drawing_holds_every_module_of_the_code_inside_a_light_border() {
        let link = format!("https://app.withhide.dev/#pair={}", "A".repeat(300));
        let picture = qr_lines(&link).unwrap();
        let qr = qrcodegen::QrCode::encode_text(&link, qrcodegen::QrCodeEcc::Low).unwrap();
        let side = usize::try_from(qr.size() + 2 * QUIET).unwrap();
        assert_eq!(picture.width, side);
        assert_eq!(picture.lines.len(), side.div_ceil(2));
        let drawn = modules(&picture);
        for (y, row) in drawn.iter().take(side).enumerate() {
            assert_eq!(row.len(), side);
            for (x, &dark) in row.iter().enumerate() {
                let (x, y) = (x as i32 - QUIET, y as i32 - QUIET);
                assert_eq!(dark, qr.get_module(x, y), "module {x},{y}");
            }
        }
    }

    #[test]
    fn pair_speaks_the_operators_language_and_keeps_english_for_a_code_it_does_not_word() {
        let korean = Words(InterfaceLanguage::Korean);
        assert_eq!(
            korean.refusal("phone_pair_from_pane"),
            Some(
                "폰 연결은 Hide 터미널 밖에서만 할 수 있어요. Hide 밖의 터미널 창에서 hide phone pair를 실행하세요."
            )
        );
        assert!(korean.window_small(69, 38).contains("가로 69칸, 세로 38줄"));
        assert_eq!(
            korean.scan(Some("Mac-mini")),
            "폰 카메라나 Hide 앱의 [QR 스캔]으로 이 QR을 찍으면 폰이 Mac-mini에 연결돼요."
        );
        // A code no sentence names, and English, keep the sentence they came with.
        assert_eq!(korean.refusal("daemon_not_running"), None);
        assert_eq!(
            Words(InterfaceLanguage::English).refusal("phone_pair_from_pane"),
            None
        );
        // Every language words every refusal `pair` itself makes.
        for language in [
            InterfaceLanguage::Korean,
            InterfaceLanguage::Japanese,
            InterfaceLanguage::SimplifiedChinese,
        ] {
            for code in [
                "phone_pair_needs_terminal",
                "phone_pair_ended",
                "phone_pair_from_pane",
                "phone_limit",
                "mobile_unreachable",
                "phone_unavailable",
                "relay_certificate_untrusted",
                "mobile_failed",
            ] {
                assert!(
                    Words(language).refusal(code).is_some(),
                    "{language:?} {code}"
                );
            }
        }
    }

    #[test]
    fn a_list_says_where_each_phone_stands() {
        let value = json!({
            "enabled": true,
            "phones": [
                {"id": "a1", "name": "iPhone", "connected": true, "road": "direct", "last_seen_ms": 0, "notifications": "on"},
                {"id": "b2", "name": "Pixel", "connected": false, "last_seen_ms": 1_000, "notifications": "unasked"},
                {"id": "c3", "name": "Galaxy", "connected": false, "rescan": true, "last_seen_ms": 1_000, "notifications": "on"},
                {"id": "d4", "name": "iPad", "connected": true, "road": "relay", "last_seen_ms": 0, "notifications": "off"},
            ],
        });
        assert_eq!(
            list_lines(&value, 1_000 + 3 * 3_600_000),
            "iPhone  connected now, direct over Tailscale  notifications on  id a1\n\
             Pixel  last seen 3 h ago  notifications not asked  id b2\n\
             Galaxy  scan the QR again: hide phone pair  notifications on  id c3\n\
             iPad  connected now  notifications off  id d4\n"
        );
        assert_eq!(
            list_lines(&json!({"enabled": true, "phones": []}), 0),
            "No phone is connected to this computer. hide phone pair adds one.\n"
        );
    }
}
