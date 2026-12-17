//! Calculator commands on top of the DUSB link, as used by the TI-84 Plus CE family.

use crate::link::*;
use std::collections::HashMap;

pub const PID_PRODUCT_NAME: u16 = 0x0002;
pub const PID_HW_VERSION: u16 = 0x0004;
pub const PID_BOOT_VERSION: u16 = 0x0009;
pub const PID_OS_VERSION: u16 = 0x000B;
pub const PID_USER_RAM: u16 = 0x000D;
pub const PID_FREE_RAM: u16 = 0x000E;
pub const PID_USER_FLASH: u16 = 0x0010;
pub const PID_FREE_FLASH: u16 = 0x0011;
pub const PID_SCREENSHOT: u16 = 0x0022;
pub const PID_BATTERY_ENOUGH: u16 = 0x002D;
pub const PID_BATTERY_LEVEL: u16 = 0x002E;
pub const PID_EXTERNAL_POWER: u16 = 0x002F;
pub const PID_OS_BUILD: u16 = 0x0048;
pub const PID_BOOT_BUILD: u16 = 0x0049;
pub const PID_EXACT_MATH: u16 = 0x004B;
pub const PID_PYTHON: u16 = 0x005D;

const AID_VAR_SIZE: u16 = 0x01;
const AID_VAR_TYPE: u16 = 0x02;
const AID_ARCHIVED: u16 = 0x03;
const AID_VAR_VERSION: u16 = 0x08;
const AID_DATATYPE: u16 = 0x11;

pub const TYPE_APP: u8 = 0x24;
pub const SCREEN_W: usize = 320;
pub const SCREEN_H: usize = 240;

#[derive(Clone, Debug, PartialEq)]
pub struct Var {
    pub name: String,
    pub kind: u8,
    pub size: u32,
    pub archived: bool,
}

pub struct Received {
    pub data: Vec<u8>,
    pub archived: bool,
    pub version: u8,
}

pub struct Calc {
    link: Link,
}

/// Type attribute as the calculator expects it: F0 <class> 00 <type>.
fn type_attr(class: u8, kind: u8) -> Vec<u8> {
    vec![0xF0, class, 0x00, kind]
}

fn push_name(p: &mut Vec<u8>, name: &str) {
    p.push(0); // no folder on TI-Z80 models
    p.push(name.len() as u8);
    p.extend_from_slice(name.as_bytes());
    p.push(0);
}

fn push_attrs(p: &mut Vec<u8>, attrs: &[(u16, Vec<u8>)]) {
    p.extend_from_slice(&(attrs.len() as u16).to_be_bytes());
    for (id, data) in attrs {
        p.extend_from_slice(&id.to_be_bytes());
        p.extend_from_slice(&(data.len() as u16).to_be_bytes());
        p.extend_from_slice(data);
    }
}

fn be(b: &[u8]) -> u64 {
    b.iter().fold(0, |a, &x| (a << 8) | x as u64)
}

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let s = self.b.get(self.pos..self.pos + n).ok_or_else(|| Error::Protocol("packet too short".into()))?;
        self.pos += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(be(self.take(2)?) as u16)
    }
}

/// Parses `count, { id u16, flag u8 (0 = present), [size u16, data] }` lists used by parameters and attributes.
fn parse_values(r: &mut Reader, count: usize) -> Result<HashMap<u16, Vec<u8>>> {
    let mut out = HashMap::new();
    for _ in 0..count {
        let id = r.u16()?;
        if r.u8()? == 0 {
            let size = r.u16()? as usize;
            out.insert(id, r.take(size)?.to_vec());
        }
    }
    Ok(out)
}

pub fn parse_var_header(d: &[u8]) -> Result<(String, HashMap<u16, Vec<u8>>)> {
    let mut r = Reader { b: d, pos: 0 };
    let folder = r.u8()? as usize;
    if folder > 0 {
        r.take(folder + 1)?;
    }
    let len = r.u8()? as usize;
    let name = if len > 0 { String::from_utf8_lossy(&r.take(len + 1)?[..len]).into_owned() } else { String::new() };
    let n = r.u16()? as usize;
    Ok((name, parse_values(&mut r, n)?))
}

pub fn parse_params(d: &[u8]) -> Result<HashMap<u16, Vec<u8>>> {
    let mut r = Reader { b: d, pos: 0 };
    let n = r.u16()? as usize;
    parse_values(&mut r, n)
}

impl Calc {
    pub async fn connect(info: &nusb::DeviceInfo) -> Result<Calc> {
        let mut calc = Calc { link: Link::open(info).await? };
        calc.link.negotiate().await?;
        calc.link.send(V_PING, &[0, 3, 0, 1, 0, 0, 0, 0, 0x07, 0xD0]).await?;
        calc.link.expect(V_MODE_SET).await?;
        Ok(calc)
    }

    pub async fn params(&mut self, ids: &[u16]) -> Result<HashMap<u16, Vec<u8>>> {
        let mut p = (ids.len() as u16).to_be_bytes().to_vec();
        ids.iter().for_each(|id| p.extend_from_slice(&id.to_be_bytes()));
        self.link.send(V_PARM_REQ, &p).await?;
        parse_params(&self.link.expect(V_PARM_DATA).await?)
    }

    pub async fn list(&mut self) -> Result<Vec<Var>> {
        let aids = [AID_VAR_SIZE, AID_VAR_TYPE, AID_ARCHIVED];
        let mut p = (aids.len() as u32).to_be_bytes().to_vec();
        aids.iter().for_each(|a| p.extend_from_slice(&a.to_be_bytes()));
        p.extend_from_slice(&[0, 1, 0, 1, 0, 1, 1]);
        self.link.send(V_DIR_REQ, &p).await?;
        let mut vars = Vec::new();
        loop {
            let (t, d) = self.link.recv_cmd(&mut |_, _| {}).await?;
            match t {
                V_EOT => break,
                V_VAR_HDR => {
                    let (name, a) = parse_var_header(&d)?;
                    let size = a.get(&AID_VAR_SIZE).map_or(0, |b| be(b) as u32);
                    let kind = a.get(&AID_VAR_TYPE).and_then(|b| b.last().copied()).unwrap_or(0xFF);
                    let archived = a.get(&AID_ARCHIVED).is_some_and(|b| b.first().is_some_and(|&x| x != 0));
                    vars.push(Var { name, kind, size, archived });
                }
                _ => return Err(Error::Protocol(format!("unexpected packet {t:04X} in file list"))),
            }
        }
        Ok(vars)
    }

    pub async fn receive(&mut self, var: &Var, progress: &mut dyn FnMut(usize, usize)) -> Result<Received> {
        let class = if var.kind == TYPE_APP { 0x0F } else { 0x07 };
        let aids = [AID_ARCHIVED, AID_VAR_VERSION, AID_VAR_SIZE];
        let mut p = Vec::new();
        push_name(&mut p, &var.name);
        p.extend_from_slice(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF]);
        p.extend_from_slice(&(aids.len() as u16).to_be_bytes());
        aids.iter().for_each(|a| p.extend_from_slice(&a.to_be_bytes()));
        push_attrs(&mut p, &[(AID_DATATYPE, type_attr(class, var.kind))]);
        p.extend_from_slice(&[0, 0]);
        self.link.send(V_VAR_REQ, &p).await?;
        let (_, attrs) = parse_var_header(&self.link.expect(V_VAR_HDR).await?)?;
        let (t, data) = self.link.recv_cmd(progress).await?;
        if t != V_VAR_CNTS {
            return Err(Error::Protocol(format!("expected variable contents, got {t:04X}")));
        }
        Ok(Received {
            data,
            archived: attrs.get(&AID_ARCHIVED).is_some_and(|b| b.first().is_some_and(|&x| x != 0)),
            version: attrs.get(&AID_VAR_VERSION).and_then(|b| b.last().copied()).unwrap_or(0),
        })
    }

    /// Sends a variable or (with kind 0x24) a Flash app.
    pub async fn send(&mut self, name: &str, kind: u8, data: &[u8], archived: bool, version: u8, progress: &mut dyn FnMut(usize)) -> Result<()> {
        let mut attrs = vec![(AID_VAR_TYPE, type_attr(0x0F, kind)), (AID_ARCHIVED, vec![archived as u8])];
        if kind != TYPE_APP {
            attrs.push((AID_VAR_VERSION, vec![0, 0, 0, version]));
        }
        let mut p = Vec::new();
        push_name(&mut p, name);
        p.extend_from_slice(&(data.len() as u32).to_be_bytes());
        p.push(0x01);
        push_attrs(&mut p, &attrs);
        self.link.send(V_RTS, &p).await?;
        self.link.expect(V_DATA_ACK).await?;
        let old = self.link.timeout;
        self.link.timeout = std::time::Duration::from_secs(60); // archiving into Flash can take a while
        let r = match self.link.send_progress(V_VAR_CNTS, data, progress).await {
            Ok(()) => self.link.expect(V_DATA_ACK).await.map(|_| ()),
            Err(e) => Err(e),
        };
        self.link.timeout = old;
        r?;
        self.link.send(V_EOT, &[]).await?;
        // The calculator needs a moment after EOT before it takes the next command.
        crate::rt::sleep(std::time::Duration::from_millis(50)).await;
        Ok(())
    }

    /// MODIF_VAR with an empty destination deletes the variable.
    pub async fn delete(&mut self, var: &Var) -> Result<()> {
        let mut p = Vec::new();
        push_name(&mut p, &var.name);
        push_attrs(&mut p, &[(AID_DATATYPE, type_attr(0x0B, var.kind))]);
        p.extend_from_slice(&[0x01, 0, 0]); // ignore protection, no folder, no new name
        push_attrs(&mut p, &[]);
        self.link.send(V_MODIF_VAR, &p).await?;
        self.link.expect(V_DATA_ACK).await.map(|_| ())
    }

    /// The CE ignores MODIF_VAR renames (tilibs disables them too), so copy under the new name, then delete.
    pub async fn rename(&mut self, var: &Var, new_name: &str) -> Result<()> {
        // Sending over an existing variable silently replaces it, so a clash would lose data.
        if new_name == var.name {
            return Ok(());
        }
        if name_taken(&self.list().await?, var.kind, new_name) {
            return Err(Error::Other(format!("{new_name} already exists on the calculator")));
        }
        let r = self.receive(var, &mut |_, _| {}).await?;
        self.send(new_name, var.kind, &r.data, var.archived, r.version, &mut |_| {}).await?;
        self.delete(var).await
    }

    /// The LCD as 320×240 RGB565 little-endian pixels.
    pub async fn screenshot(&mut self) -> Result<Vec<u8>> {
        self.link.send(V_PARM_REQ, &[0, 1, 0, 0x22]).await?;
        let d = self.link.expect(V_PARM_DATA).await?;
        if d.len() < 7 || be(&d[0..2]) != 1 || be(&d[2..4]) != PID_SCREENSHOT as u64 || d[4] != 0 {
            return Err(Error::Protocol("bad screenshot reply".into()));
        }
        let px = d[7..].to_vec();
        if px.len() != SCREEN_W * SCREEN_H * 2 {
            return Err(Error::Protocol(format!("screenshot has {} bytes", px.len())));
        }
        Ok(px)
    }
}

/// Programs and protected programs share one namespace.
pub fn same_slot(a: u8, b: u8) -> bool {
    let norm = |k: u8| if k == 0x06 { 0x05 } else { k };
    norm(a) == norm(b)
}

fn name_taken(vars: &[Var], kind: u8, name: &str) -> bool {
    vars.iter().any(|v| v.name == name && same_slot(v.kind, kind))
}

pub fn rgb565_to_rgba(px: &[u8]) -> Vec<u8> {
    px.chunks_exact(2)
        .flat_map(|c| {
            let v = u16::from_le_bytes([c[0], c[1]]);
            let (r, g, b) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
            [(r * 255 / 31) as u8, (g * 255 / 63) as u8, (b * 255 / 31) as u8, 255]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_target_clashes_across_protected_and_plain_programs() {
        let v = |name: &str, kind| Var { name: name.into(), kind, size: 0, archived: false };
        let vars = [v("GAME", 0x06), v("DATA", 0x15)];
        assert!(name_taken(&vars, 0x05, "GAME"));
        assert!(name_taken(&vars, 0x15, "DATA"));
        assert!(!name_taken(&vars, 0x05, "DATA"));
        assert!(!name_taken(&vars, 0x05, "NEW"));
    }

    #[test]
    fn parses_a_variable_header() {
        let d = [0, 4, b'P', b'R', b'G', b'M', 0, 0, 2, 0, 1, 0, 0, 4, 0, 0, 1, 0, 0, 3, 0, 0, 1, 1];
        let (name, a) = parse_var_header(&d).unwrap();
        assert_eq!(name, "PRGM");
        assert_eq!(be(&a[&AID_VAR_SIZE]), 256);
        assert_eq!(a[&AID_ARCHIVED], vec![1]);
    }

    #[test]
    fn skips_missing_parameters() {
        let d = [0, 2, 0, 0x0B, 1, 0, 0x2D, 0, 0, 1, 1];
        let p = parse_params(&d).unwrap();
        assert!(!p.contains_key(&0x0B));
        assert_eq!(p[&0x2D], vec![1]);
    }

    #[test]
    fn converts_rgb565() {
        assert_eq!(rgb565_to_rgba(&[0xFF, 0xFF]), vec![255, 255, 255, 255]);
        assert_eq!(rgb565_to_rgba(&[0x00, 0xF8]), vec![255, 0, 0, 255]);
    }
}
