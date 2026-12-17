//! DUSB ("Direct USB") transport used by the TI-84 Plus CE family.
//! Raw packets: [size u32 BE][type u8][data]. Virtual packets ride on raw packets as
//! [size u32 BE][type u16 BE][data], split over as many raw packets as the negotiated size needs.

use nusb::transfer::{Buffer, Bulk, In, Out};
use nusb::Endpoint;
use crate::rt;
use std::time::Duration;

pub const TI_VID: u16 = 0x0451;
pub const CE_PID: u16 = 0xE008;

const RAW_BUF_REQ: u8 = 1;
const RAW_BUF_ALLOC: u8 = 2;
const RAW_DATA: u8 = 3;
const RAW_DATA_LAST: u8 = 4;
const RAW_ACK: u8 = 5;

pub const V_PING: u16 = 0x0001;
pub const V_PARM_REQ: u16 = 0x0007;
pub const V_PARM_DATA: u16 = 0x0008;
pub const V_DIR_REQ: u16 = 0x0009;
pub const V_VAR_HDR: u16 = 0x000A;
pub const V_RTS: u16 = 0x000B;
pub const V_VAR_REQ: u16 = 0x000C;
pub const V_VAR_CNTS: u16 = 0x000D;
pub const V_MODIF_VAR: u16 = 0x0010;
pub const V_MODE_SET: u16 = 0x0012;
pub const V_DATA_ACK: u16 = 0xAA00;
pub const V_DELAY_ACK: u16 = 0xBB00;
pub const V_EOT: u16 = 0xDD00;
pub const V_ERROR: u16 = 0xEE00;

/// The CE family advertises a bigger buffer than it handles.
const CE_MAX_RAW: usize = 1018;

#[derive(Debug)]
pub enum Error {
    Usb(String),
    Timeout,
    Protocol(String),
    Calc(u16),
    Other(String),
}

impl Error {
    /// Errors after which the link can't be trusted and must be reopened.
    pub fn is_fatal(&self) -> bool {
        matches!(self, Error::Usb(_) | Error::Timeout | Error::Protocol(_))
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::Usb(e) => write!(f, "USB error: {e}"),
            Error::Timeout => write!(f, "The calculator stopped responding"),
            Error::Protocol(e) => write!(f, "Unexpected reply from the calculator: {e}"),
            Error::Calc(code) => write!(f, "{}", calc_error_text(*code)),
            Error::Other(e) => write!(f, "{e}"),
        }
    }
}

pub fn calc_error_text(code: u16) -> String {
    format!("The calculator refused the request (error 0x{code:04X}). Make sure it's on the home screen and not busy, then try again.")
}

pub type Result<T> = std::result::Result<T, Error>;

fn usb<E: std::fmt::Display>(e: E) -> Error {
    Error::Usb(e.to_string())
}

pub struct Link {
    _iface: nusb::Interface,
    out: Endpoint<Bulk, Out>,
    inp: Endpoint<Bulk, In>,
    out_mps: usize,
    rx: Vec<u8>,
    max_raw: usize,
    pub timeout: Duration,
}

impl Link {
    pub async fn open(info: &nusb::DeviceInfo) -> Result<Link> {
        let dev = rt::usb(info.open()).await.map_err(usb)?;
        let iface = rt::usb(dev.claim_interface(0)).await.map_err(usb)?;
        let (mut ep_in, mut ep_out) = (None, None);
        if let Some(desc) = iface.descriptor() {
            for ep in desc.endpoints() {
                if ep.transfer_type() == nusb::descriptors::TransferType::Bulk {
                    match ep.direction() {
                        nusb::transfer::Direction::In => ep_in = ep_in.or(Some(ep.address())),
                        nusb::transfer::Direction::Out => ep_out = ep_out.or(Some(ep.address())),
                    }
                }
            }
        }
        let inp = iface.endpoint::<Bulk, In>(ep_in.unwrap_or(0x81)).map_err(usb)?;
        let out = iface.endpoint::<Bulk, Out>(ep_out.unwrap_or(0x02)).map_err(usb)?;
        let out_mps = out.max_packet_size().max(8);
        Ok(Link { _iface: iface, out, inp, out_mps, rx: Vec::new(), max_raw: CE_MAX_RAW, timeout: Duration::from_secs(10) })
    }

    async fn write(&mut self, bytes: Vec<u8>) -> Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        let c = self.out.transfer_blocking(bytes.into(), self.timeout);
        #[cfg(target_arch = "wasm32")]
        let c = {
            self.out.submit(bytes.into());
            // WebUSB can't cancel a transfer; a timeout drops the whole link instead.
            rt::timeout(self.timeout, self.out.next_complete()).await.ok_or(Error::Timeout)?
        };
        match c.status {
            Ok(()) => Ok(()),
            Err(nusb::transfer::TransferError::Cancelled) => Err(Error::Timeout),
            Err(e) => Err(usb(e)),
        }
    }

    async fn read_exact(&mut self, n: usize) -> Result<Vec<u8>> {
        while self.rx.len() < n {
            let mps = self.inp.max_packet_size().max(8);
            let mut buf = Buffer::new(mps * (4096 / mps).max(1));
            buf.set_requested_len(mps * (4096 / mps).max(1));
            #[cfg(not(target_arch = "wasm32"))]
            let c = self.inp.transfer_blocking(buf, self.timeout);
            #[cfg(target_arch = "wasm32")]
            let c = {
                self.inp.submit(buf);
                rt::timeout(self.timeout, self.inp.next_complete()).await.ok_or(Error::Timeout)?
            };
            match c.status {
                Ok(()) => self.rx.extend_from_slice(&c.buffer[..c.actual_len]),
                Err(nusb::transfer::TransferError::Cancelled) => return Err(Error::Timeout),
                Err(e) => return Err(usb(e)),
            }
        }
        Ok(self.rx.drain(..n).collect())
    }

    async fn send_raw(&mut self, kind: u8, data: &[u8]) -> Result<()> {
        let mut pkt = Vec::with_capacity(data.len() + 5);
        pkt.extend_from_slice(&(data.len() as u32).to_be_bytes());
        pkt.push(kind);
        pkt.extend_from_slice(data);
        let zlp = kind == RAW_DATA_LAST && pkt.len() % self.out_mps == 0;
        self.write(pkt).await?;
        if zlp {
            self.write(Vec::new()).await?;
        }
        Ok(())
    }

    async fn recv_raw(&mut self) -> Result<(u8, Vec<u8>)> {
        let head = self.read_exact(5).await?;
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        if size > 0x10000 || !(1..=5).contains(&head[4]) {
            self.rx.clear();
            return Err(Error::Protocol(format!("bad raw packet (type {}, {size} bytes)", head[4])));
        }
        Ok((head[4], self.read_exact(size).await?))
    }

    /// Buffer size negotiation; the calculator answers with the largest raw packet it accepts.
    pub async fn negotiate(&mut self) -> Result<()> {
        self.rx.clear();
        self.send_raw(RAW_BUF_REQ, &1024u32.to_be_bytes()).await?;
        let (kind, data) = self.recv_raw().await?;
        if kind != RAW_BUF_ALLOC || data.len() != 4 {
            return Err(Error::Protocol(format!("expected buffer size reply, got raw type {kind}")));
        }
        let size = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
        self.max_raw = size.clamp(16, CE_MAX_RAW);
        Ok(())
    }

    async fn recv_ack(&mut self) -> Result<()> {
        let (mut kind, mut data) = self.recv_raw().await?;
        if kind == RAW_BUF_REQ && data.len() == 4 {
            let size = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
            self.send_raw(RAW_BUF_ALLOC, &size.to_be_bytes()).await?;
            self.max_raw = (size as usize).clamp(16, CE_MAX_RAW);
            (kind, data) = self.recv_raw().await?;
        }
        if kind != RAW_ACK || data.first() != Some(&0xE0) {
            return Err(Error::Protocol(format!("expected acknowledgement, got raw type {kind}")));
        }
        Ok(())
    }

    pub async fn send(&mut self, vtype: u16, payload: &[u8]) -> Result<()> {
        self.send_progress(vtype, payload, &mut |_| {}).await
    }

    pub async fn send_progress(&mut self, vtype: u16, payload: &[u8], progress: &mut dyn FnMut(usize)) -> Result<()> {
        let mut whole = Vec::with_capacity(payload.len() + 6);
        whole.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        whole.extend_from_slice(&vtype.to_be_bytes());
        whole.extend_from_slice(payload);
        let mut sent = 0;
        for chunk in split(&whole, self.max_raw) {
            sent += chunk.len();
            let kind = if sent == whole.len() { RAW_DATA_LAST } else { RAW_DATA };
            self.send_raw(kind, chunk).await?;
            self.recv_ack().await?;
            progress(sent.saturating_sub(6));
        }
        Ok(())
    }

    pub async fn recv_progress(&mut self, progress: &mut dyn FnMut(usize, usize)) -> Result<(u16, Vec<u8>)> {
        let (mut declared, mut vtype, mut data) = (0usize, 0u16, Vec::new());
        let mut first = true;
        loop {
            let (kind, raw) = self.recv_raw().await?;
            if kind != RAW_DATA && kind != RAW_DATA_LAST {
                return Err(Error::Protocol(format!("expected data, got raw type {kind}")));
            }
            if first {
                if raw.len() < 6 {
                    return Err(Error::Protocol("short virtual packet".into()));
                }
                declared = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
                vtype = u16::from_be_bytes([raw[4], raw[5]]);
                data.reserve(declared.min(4 << 20));
                data.extend_from_slice(&raw[6..]);
                first = false;
            } else {
                data.extend_from_slice(&raw);
            }
            self.send_raw(RAW_ACK, &[0xE0, 0x00]).await?;
            progress(data.len(), declared);
            if kind == RAW_DATA_LAST {
                break;
            }
        }
        if data.len() != declared {
            return Err(Error::Protocol(format!("declared {declared} bytes, got {}", data.len())));
        }
        Ok((vtype, data))
    }

    /// Receives the next command, waiting out delay requests and turning error packets into errors.
    pub async fn recv_cmd(&mut self, progress: &mut dyn FnMut(usize, usize)) -> Result<(u16, Vec<u8>)> {
        loop {
            let (t, d) = self.recv_progress(progress).await?;
            match t {
                V_DELAY_ACK if d.len() >= 4 => {
                    let us = u32::from_be_bytes([d[0], d[1], d[2], d[3]]).min(400_000);
                    rt::sleep(Duration::from_micros(us as u64)).await;
                }
                V_ERROR if d.len() >= 2 => return Err(Error::Calc(u16::from_be_bytes([d[0], d[1]]))),
                _ => return Ok((t, d)),
            }
        }
    }

    pub async fn expect(&mut self, want: u16) -> Result<Vec<u8>> {
        let (t, d) = self.recv_cmd(&mut |_, _| {}).await?;
        if t != want {
            return Err(Error::Protocol(format!("expected packet {want:04X}, got {t:04X}")));
        }
        Ok(d)
    }
}

/// Splits a virtual packet into raw-packet-sized chunks. An empty packet still needs one chunk.
fn split(whole: &[u8], max: usize) -> Vec<&[u8]> {
    whole.chunks(max.max(1)).collect()
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn splits_into_raw_sized_chunks() {
        let whole = vec![0u8; 2500];
        let parts = split(&whole, 1018);
        assert_eq!(parts.iter().map(|p| p.len()).collect::<Vec<_>>(), vec![1018, 1018, 464]);
        assert_eq!(split(&[1, 2, 3, 4, 5, 6], 1018).len(), 1);
    }
}
