//! TI file formats: variable files (.8xp, .8xv, ...) and Flash app files (.8ek),
//! plus conversion between the tokenized names in files and the UTF-8 names used over USB.

use crate::calc::TYPE_APP;

pub const SIG_VAR: &[u8; 8] = b"**TI83F*";
pub const SIG_FLASH: &[u8; 8] = b"**TIFL**";

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Name as the calculator shows it over USB (e.g. "PRGM", "L₁", "Str1").
    pub name: String,
    pub kind: u8,
    pub version: u8,
    pub archived: bool,
    pub data: Vec<u8>,
}

pub fn kind_name(kind: u8) -> &'static str {
    match kind {
        0x00 | 0x18 | 0x1C | 0x20 | 0x21 => "Real",
        0x01 => "List",
        0x02 => "Matrix",
        0x03 | 0x0B => "Equation",
        0x04 => "String",
        0x05 => "Program",
        0x06 => "Protected program",
        0x07 => "Picture",
        0x08 => "Graph database",
        0x0C | 0x1B | 0x1D | 0x1E | 0x1F => "Complex",
        0x0D => "Complex list",
        0x0F => "Window",
        0x10 => "Zoom",
        0x11 => "Table setup",
        0x15 => "AppVar",
        0x17 => "Group",
        0x1A => "Image",
        0x24 => "App",
        _ => "Variable",
    }
}

pub fn extension(kind: u8) -> &'static str {
    match kind {
        0x00 | 0x18 | 0x1C | 0x20 | 0x21 => "8xn",
        0x01 | 0x0D => "8xl",
        0x02 => "8xm",
        0x03 | 0x0B => "8xy",
        0x04 => "8xs",
        0x05 | 0x06 => "8xp",
        0x07 => "8ci",
        0x08 => "8xd",
        0x0C | 0x1B | 0x1D | 0x1E | 0x1F => "8xc",
        0x0F => "8xw",
        0x10 => "8xz",
        0x11 => "8xt",
        0x15 => "8xv",
        0x17 => "8cg",
        0x1A => "8ca",
        0x24 => "8ek",
        _ => "8xg",
    }
}

pub fn is_ti_file(path: &std::path::Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    ext.len() == 3 && (ext.starts_with("8x") || ext.starts_with("8c") || ext == "8ek")
}

fn ti_char(b: u8) -> char {
    match b {
        0x5B => 'θ',
        0x80..=0x89 => char::from_u32(0x2080 + (b - 0x80) as u32).unwrap_or('?'),
        0x0D => '⊺',
        0xC1 => '[',
        _ => b as char,
    }
}

fn from_ti_char(c: char) -> Option<u8> {
    match c {
        'θ' => Some(0x5B),
        '₀'..='₉' => Some(0x80 + (c as u32 - 0x2080) as u8),
        '⊺' => Some(0x0D),
        c if c.is_ascii() => Some(c as u8),
        _ => None,
    }
}

/// Token digit n (0 = first) as shown by the calculator: 1..9 then 0.
fn digit(n: u8) -> u8 {
    if n == 9 { 0 } else { n + 1 }
}

fn sub(n: u8) -> char {
    char::from_u32(0x2080 + digit(n) as u32).unwrap_or('?')
}

/// File (tokenized) name -> USB name.
pub fn wire_name(raw: &[u8], kind: u8) -> String {
    // Tokenized names (L₁ is 5D 00) carry a zero as their second byte, so only look for the end after it.
    let skip = if matches!(raw.first(), Some(0x5C | 0x5D | 0x5E | 0x60 | 0x61 | 0xAA | 0x3C)) { 2.min(raw.len()) } else { 0 };
    let raw = &raw[..raw[skip..].iter().position(|&b| b == 0).map_or(raw.len(), |p| p + skip)];
    let plain = |r: &[u8]| r.iter().map(|&b| ti_char(b)).collect::<String>();
    match kind {
        0x0F => return "Window".into(),
        0x10 => return "RclWindw".into(),
        0x11 => return "TblSet".into(),
        _ => {}
    }
    let (Some(&t1), Some(&t2)) = (raw.first(), raw.get(1)) else { return plain(raw) };
    match t1 {
        0x5D if t2 <= 9 => format!("L{}", sub(t2)),
        0x5D => plain(&raw[1..]),
        0x5C if t2 <= 9 => format!("[{}]", (b'A' + t2) as char),
        0x5E => match t2 {
            0x10..=0x19 => format!("Y{}", sub(t2 - 0x10)),
            0x20..=0x2B => format!("{}{}⊺", if t2 % 2 == 0 { 'X' } else { 'Y' }, sub((t2 - 0x20) / 2)),
            0x40..=0x45 => format!("r{}", sub(t2 - 0x40)),
            0x80 => "u".into(),
            0x81 => "v".into(),
            0x82 => "w".into(),
            _ => plain(raw),
        },
        0x60 => format!("Pic{}", digit(t2)),
        0x61 => format!("GDB{}", digit(t2)),
        0xAA => format!("Str{}", digit(t2)),
        0x3C if kind == 0x1A => format!("Image{}", digit(t2)),
        _ => plain(raw),
    }
}

/// USB name -> file (tokenized) name, at most 8 bytes.
pub fn file_name(name: &str, kind: u8) -> Vec<u8> {
    let chars: Vec<char> = name.chars().collect();
    let undigit = |c: char| c.to_digit(10).map(|d| if d == 0 { 9 } else { d as u8 - 1 });
    let unsub = |c: char| ('₀'..='₉').contains(&c).then(|| { let d = c as u32 - 0x2080; if d == 0 { 9 } else { d as u8 - 1 } });
    let numbered = |prefix: &str, tok: u8| -> Option<Vec<u8>> {
        let rest = name.strip_prefix(prefix)?;
        let mut it = rest.chars();
        let n = undigit(it.next()?)?;
        it.next().is_none().then(|| vec![tok, n])
    };
    let tokenized = match (kind, chars.as_slice()) {
        (0x0F | 0x10 | 0x11, _) => Some(vec![]),
        (0x01 | 0x0D, ['L', d]) if unsub(*d).is_some() => unsub(*d).map(|n| vec![0x5D, n]),
        (0x01 | 0x0D, _) => Some([0x5D].into_iter().chain(name.chars().filter_map(from_ti_char).take(7)).collect()),
        (0x02, ['[', c, ']']) if c.is_ascii_uppercase() => Some(vec![0x5C, *c as u8 - b'A']),
        (0x03 | 0x0B, ['Y', d]) => unsub(*d).map(|n| vec![0x5E, 0x10 + n]),
        (0x03 | 0x0B, [xy @ ('X' | 'Y'), d, '⊺']) => unsub(*d).map(|n| vec![0x5E, 0x20 + 2 * n + (*xy == 'Y') as u8]),
        (0x03 | 0x0B, ['r', d]) => unsub(*d).map(|n| vec![0x5E, 0x40 + n]),
        (0x03 | 0x0B, ['u']) => Some(vec![0x5E, 0x80]),
        (0x03 | 0x0B, ['v']) => Some(vec![0x5E, 0x81]),
        (0x03 | 0x0B, ['w']) => Some(vec![0x5E, 0x82]),
        (0x07, _) => numbered("Pic", 0x60),
        (0x08, _) => numbered("GDB", 0x61),
        (0x04, _) => numbered("Str", 0xAA),
        (0x1A, _) => numbered("Image", 0x3C),
        _ => None,
    };
    tokenized.unwrap_or_else(|| name.chars().filter_map(from_ti_char).take(8).collect())
}

fn le16(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]) as usize)
}

/// Reads every variable in a .8x* file.
pub fn read_vars(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    if bytes.len() < 0x37 + 2 || &bytes[..8] != SIG_VAR {
        return Err("not a TI-83 Plus/84 Plus family variable file".into());
    }
    let len = le16(bytes, 0x35).ok_or("truncated header")?;
    let end = 0x37 + len;
    if end > bytes.len() {
        return Err("file is shorter than its header says".into());
    }
    let mut at = 0x37;
    let mut out = Vec::new();
    while at < end {
        let head = le16(bytes, at).ok_or("truncated entry")?;
        let size = le16(bytes, at + 2).ok_or("truncated entry")?;
        let kind = *bytes.get(at + 4).ok_or("truncated entry")?;
        let raw_name = bytes.get(at + 5..at + 13).ok_or("truncated entry")?;
        let (version, archived) = if head >= 0x0D { (bytes[at + 13], bytes[at + 14] & 0x80 != 0) } else { (0, false) };
        let data_at = at + 2 + head + 2;
        let data = bytes.get(data_at..data_at + size).ok_or("variable data is cut off")?;
        out.push(Entry { name: wire_name(raw_name, kind), kind, version, archived, data: data.to_vec() });
        at = data_at + size;
    }
    if out.is_empty() {
        return Err("the file contains no variables".into());
    }
    Ok(out)
}

/// Writes variables to a .8x* file (several entries make a group-style multi-variable file).
pub fn write_vars(entries: &[Entry]) -> Vec<u8> {
    let mut body = Vec::new();
    for e in entries {
        let mut name = file_name(&e.name, e.kind);
        name.resize(8, 0);
        body.extend_from_slice(&0x0Du16.to_le_bytes());
        body.extend_from_slice(&(e.data.len() as u16).to_le_bytes());
        body.push(e.kind);
        body.extend_from_slice(&name);
        body.push(e.version);
        body.push(if e.archived { 0x80 } else { 0 });
        body.extend_from_slice(&(e.data.len() as u16).to_le_bytes());
        body.extend_from_slice(&e.data);
    }
    let mut out = SIG_VAR.to_vec();
    out.extend_from_slice(&[0x1A, 0x0A, 0x00]);
    let mut comment = b"Created by RustyTI".to_vec();
    comment.resize(42, 0);
    out.extend_from_slice(&comment);
    out.extend_from_slice(&(body.len() as u16).to_le_bytes());
    let sum = body.iter().fold(0u16, |s, &b| s.wrapping_add(b as u16));
    out.extend_from_slice(&body);
    out.extend_from_slice(&sum.to_le_bytes());
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlashApp {
    pub name: String,
    pub data: Vec<u8>,
}

/// Reads a Flash app (.8ek). OS files are refused on purpose.
pub fn read_app(bytes: &[u8]) -> Result<FlashApp, String> {
    if bytes.len() < 78 || &bytes[..8] != SIG_FLASH {
        return Err("not a TI Flash file".into());
    }
    let name_len = (bytes[16] as usize).min(8);
    let name: String = bytes[17..17 + name_len].iter().map(|&b| b as char).collect();
    let (device, kind) = (bytes[48], bytes[49]);
    if kind == 0x23 {
        return Err("this is an OS update; RustyTI doesn't install operating systems".into());
    }
    if kind != TYPE_APP || device != 0x73 {
        return Err("not a TI-84 Plus CE Flash app".into());
    }
    let len = u32::from_le_bytes([bytes[74], bytes[75], bytes[76], bytes[77]]) as usize;
    let data = bytes.get(78..78 + len).ok_or("app data is cut off")?;
    if data.first() != Some(&0x81) {
        return Err("app data doesn't start with an app header".into());
    }
    Ok(FlashApp { name: name.trim_end_matches('\0').to_string(), data: data.to_vec() })
}

pub fn write_app(app: &FlashApp) -> Vec<u8> {
    let mut out = SIG_FLASH.to_vec();
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]); // revision, flags, object type, date
    let name: Vec<u8> = app.name.bytes().take(8).collect();
    out.push(name.len() as u8);
    out.extend_from_slice(&name);
    out.resize(48, 0);
    out.extend_from_slice(&[0x73, TYPE_APP]);
    out.resize(73, 0);
    out.push(0x13); // hardware id of the eZ80 models
    out.extend_from_slice(&(app.data.len() as u32).to_le_bytes());
    out.extend_from_slice(&app.data);
    out
}

pub enum Item {
    Var(Entry),
    App(FlashApp),
}

impl Item {
    pub fn name(&self) -> &str {
        match self {
            Item::Var(e) => &e.name,
            Item::App(a) => &a.name,
        }
    }
    pub fn kind(&self) -> u8 {
        match self {
            Item::Var(e) => e.kind,
            Item::App(_) => TYPE_APP,
        }
    }
}

/// Opens any supported file and returns what it holds.
pub fn read_any(bytes: &[u8]) -> Result<Vec<Item>, String> {
    if bytes.starts_with(SIG_FLASH) {
        Ok(vec![Item::App(read_app(bytes)?)])
    } else {
        Ok(read_vars(bytes)?.into_iter().map(Item::Var).collect())
    }
}

pub fn file_bytes(item: &Item) -> Vec<u8> {
    match item {
        Item::Var(e) => write_vars(std::slice::from_ref(e)),
        Item::App(a) => write_app(a),
    }
}

/// A file name safe for Windows: "L₁" becomes "L1", θ becomes "theta".
pub fn safe_file_stem(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| match c {
            '₀'..='₉' => char::from_digit(c as u32 - 0x2080, 10).unwrap_or('_'),
            'θ' => 'θ',
            '[' | ']' => '_',
            '⊺' => 'T',
            c if c.is_alphanumeric() || c == '_' || c == '-' => c,
            _ => '_',
        })
        .collect();
    if s.trim_matches('_').is_empty() { "var".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for (raw, kind, wire) in [
            (vec![0x5D, 0x00], 0x01, "L₁"),
            (vec![0x5D, 0x05], 0x01, "L₆"),
            (vec![0x5C, 0x02], 0x02, "[C]"),
            (vec![0x5E, 0x10], 0x03, "Y₁"),
            (vec![0x5E, 0x19], 0x03, "Y₀"),
            (vec![0x5E, 0x21], 0x03, "Y₁⊺"),
            (vec![0x60, 0x09], 0x07, "Pic0"),
            (vec![0xAA, 0x00], 0x04, "Str1"),
            (vec![0x3C, 0x01], 0x1A, "Image2"),
            (b"HELLO".to_vec(), 0x05, "HELLO"),
            (vec![b'A', 0x5B], 0x05, "Aθ"),
            (vec![0x5D, b'A', b'B', b'C'], 0x01, "ABC"),
            (vec![0x5D, b'L', b'A'], 0x01, "LA"),
        ] {
            assert_eq!(wire_name(&raw, kind), wire, "wire name of {raw:02X?}");
            assert_eq!(file_name(wire, kind), raw, "file name of {wire}");
        }
    }

    #[test]
    fn var_file_round_trips_with_checksum() {
        let e = Entry { name: "HELLO".into(), kind: 0x05, version: 0, archived: true, data: vec![3, 0, 0xDE, 0x2A, 0x41] };
        let bytes = write_vars(std::slice::from_ref(&e));
        assert_eq!(&bytes[..11], b"**TI83F*\x1A\x0A\x00");
        let body = &bytes[0x37..bytes.len() - 2];
        let sum = body.iter().fold(0u16, |s, &b| s.wrapping_add(b as u16));
        assert_eq!(u16::from_le_bytes([bytes[bytes.len() - 2], bytes[bytes.len() - 1]]), sum);
        assert_eq!(read_vars(&bytes).unwrap(), vec![e]);
    }

    #[test]
    fn rejects_garbage_and_truncation() {
        assert!(read_vars(b"hello").is_err());
        let e = Entry { name: "A".into(), kind: 0x00, version: 0, archived: false, data: vec![0; 9] };
        let bytes = write_vars(&[e]);
        assert!(read_vars(&bytes[..bytes.len() - 6]).is_err());
    }

    /// cargo test -- --ignored, with RUSTYTI_SAMPLES pointing at a folder of real TI files.
    #[test]
    #[ignore = "needs RUSTYTI_SAMPLES"]
    fn real_files_round_trip() {
        let root = std::path::PathBuf::from(std::env::var("RUSTYTI_SAMPLES").expect("RUSTYTI_SAMPLES"));
        let mut stack = vec![root];
        let (mut files, mut programs, mut failures) = (0, 0, Vec::new());
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if !is_ti_file(&p) {
                    continue;
                }
                files += 1;
                let bytes = std::fs::read(&p).unwrap();
                let items = match read_any(&bytes) {
                    Ok(i) => i,
                    Err(err) => {
                        failures.push(format!("{}: {err}", p.display()));
                        continue;
                    }
                };
                for item in items {
                    let again = read_any(&file_bytes(&item)).map(|v| v.into_iter().next().map(|i| (i.name().to_string(), i.kind())));
                    if again != Ok(Some((item.name().to_string(), item.kind()))) {
                        failures.push(format!("{}: {} doesn't round trip", p.display(), item.name()));
                    }
                    if let Item::Var(e) = &item {
                        if matches!(e.kind, 0x05 | 0x06) && !crate::tokens::is_compiled(&e.data) {
                            programs += 1;
                            let toks = crate::tokens::program_tokens(&e.data);
                            match crate::tokens::tokenize(&crate::tokens::detokenize(toks)) {
                                Ok(t) if t == toks => {}
                                Ok(t) => {
                                    let at = t.iter().zip(toks).position(|(a, b)| a != b).unwrap_or(t.len().min(toks.len()));
                                    failures.push(format!("{} ({}): tokens differ at byte {at}: {:02X?} vs {:02X?}", p.display(), e.name, &toks[at..(at + 6).min(toks.len())], &t[at..(at + 6).min(t.len())]));
                                }
                                Err(err) => failures.push(format!("{} ({}): {err}", p.display(), e.name)),
                            }
                        }
                    }
                }
            }
        }
        println!("{files} files, {programs} TI-BASIC programs");
        assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
    }

    #[test]
    fn app_file_round_trips_and_refuses_os() {
        let app = FlashApp { name: "CabriJr".into(), data: vec![0x81, 0x0F, 0, 0, 0, 0] };
        let bytes = write_app(&app);
        assert_eq!(read_app(&bytes).unwrap(), app);
        let mut os = bytes.clone();
        os[49] = 0x23;
        assert!(read_app(&os).unwrap_err().contains("OS"));
    }
}
