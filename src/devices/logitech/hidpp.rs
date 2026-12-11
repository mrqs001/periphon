//! Logitech HID++ 2.0 requests over Linux hidraw. The same report format works on
//! direct Bluetooth and a numbered receiver slot. Notifications have software ID zero.
use super::{MODELS, Model};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const DEVICE_NAME: u16 = 0x0005;
const REPLY_TIMEOUT: Duration = Duration::from_millis(950);
const BOLT_WAKE_TIMEOUT: Duration = Duration::from_millis(2200);

pub struct Endpoint {
    pub software_id: u8,
    file: File,
    pub slot: u8,
    features: HashMap<u16, u8>,
    pub transport: &'static str,
    pub location: String,
    pub pressed: bool,
    pub ring_edges: Vec<bool>,
    pub ring_index: Option<u8>,
}
impl Endpoint {
    fn open(path: &Path, slot: u8, bt: bool) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)?;
        Ok(Self {
            software_id: 9,
            file,
            slot,
            features: HashMap::new(),
            transport: if bt { "Bluetooth" } else { "Logi Bolt" },
            location: path.display().to_string(),
            pressed: false,
            ring_edges: vec![],
            ring_index: None,
        })
    }
    pub fn call(&mut self, feature: u16, function: u8, args: &[u8]) -> io::Result<Vec<u8>> {
        let index = self.feature(feature)?;
        let data = self.exchange(index, function, args, REPLY_TIMEOUT)?;
        let minimum = match (feature, function) {
            (3, 0) | (0x2201, 2) | (0x1b04, 2) => 5,
            (0x2201, 1) | (0x4531, 0) => 7,
            (0x1b04, 1) => 8,
            (0x1982, 0) => 12,
            (0x4531, 1) => 4,
            (0x2111, 1) => 3,
            (0x2110, 0) | (0x2150, 1) | (0x40a3, 0) => 2,
            _ => 1,
        };
        if data.len() < minimum {
            return Err(io::Error::other("Incomplete HID++ report"));
        }
        Ok(data)
    }
    pub fn feature(&mut self, feature: u16) -> io::Result<u8> {
        if let Some(i) = self.features.get(&feature) {
            return if *i == 0 {
                Err(io::Error::other("Feature unavailable"))
            } else {
                Ok(*i)
            };
        }
        // Discovery starts with the name lookup. An idle Bolt keyboard can
        // take over a second to answer it. Never replay a write to wake it.
        let timeout = if self.transport == "Logi Bolt"
            && feature == DEVICE_NAME
            && self.features.is_empty()
        {
            BOLT_WAKE_TIMEOUT
        } else {
            REPLY_TIMEOUT
        };
        let i = self.exchange(0, 0, &feature.to_be_bytes(), timeout)?[0];
        self.features.insert(feature, i);
        if i == 0 {
            Err(io::Error::other("Feature unavailable"))
        } else {
            Ok(i)
        }
    }
    fn notification(&mut self, b: &[u8]) {
        if b.len() >= 8 && b[1] == self.slot && Some(b[2]) == self.ring_index && b[3] == 0 {
            let down = b[4..].as_chunks::<2>().0.contains(&[1, 0xa0]);
            if down != self.pressed {
                self.ring_edges.push(down)
            }
            self.pressed = down;
        }
    }
    pub fn pump(&mut self) {
        let mut b = [0; 64];
        for _ in 0..64 {
            match self.file.read(&mut b) {
                Ok(n) if n >= 4 => self.notification(&b[..n]),
                _ => break,
            }
        }
    }
    fn exchange(
        &mut self,
        index: u8,
        function: u8,
        args: &[u8],
        timeout: Duration,
    ) -> io::Result<Vec<u8>> {
        if args.len() > 16 {
            return Err(io::Error::other("Oversized HID++ request"));
        }
        let mut msg = [0u8; 20];
        msg[..4].copy_from_slice(&[0x11, self.slot, index, (function << 4) | self.software_id]);
        msg[4..4 + args.len()].copy_from_slice(args);
        self.pump();
        self.file.write_all(&msg)?;
        let deadline = Instant::now() + timeout;
        let mut b = [0; 64];
        while Instant::now() < deadline {
            match self.file.read(&mut b) {
                Ok(n) if n >= 7 && matches!(b[0], 0x10 | 0x11) && b[1] == self.slot => {
                    if b[2..4] == msg[2..4] {
                        let result = b[4..n.min(20)].to_vec();
                        return Ok(result);
                    }
                    if matches!(b[2], 0xff | 0x8f) && b[3..5] == msg[2..4] {
                        return Err(io::Error::other("Device declined the HID++ request"));
                    }
                    self.notification(&b[..n]);
                }
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2))
                }
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Device did not reply",
        ))
    }
    fn identity(&mut self) -> io::Result<String> {
        let p = self.call(3, 0, &[])?;
        let unit = u32::from_be_bytes(p[1..5].try_into().unwrap());
        if unit == 0 {
            return Err(io::Error::other("Missing device identity"));
        }
        Ok(format!("{unit:08x}"))
    }
    fn name(&mut self) -> io::Result<String> {
        let size = usize::from(self.call(DEVICE_NAME, 0, &[])?[0]);
        if size == 0 || size > 100 {
            return Err(io::Error::other("Invalid device name"));
        }
        let mut bytes = Vec::new();
        while bytes.len() < size {
            let part = self.call(DEVICE_NAME, 1, &[bytes.len() as u8])?;
            bytes.extend_from_slice(&part[..(size - bytes.len()).min(part.len())]);
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}
pub struct Device {
    pub io: Endpoint,
    pub model: &'static Model,
    pub id: String,
}
impl Device {
    pub fn duplicate(&self) -> io::Result<Self> {
        let io = Endpoint::open(
            Path::new(&self.io.location),
            self.io.slot,
            self.io.transport == "Bluetooth",
        )?;
        let mut d = Self {
            io,
            model: self.model,
            id: self.id.clone(),
        };
        if !d.same_unit() {
            return Err(io::Error::other("Device changed"));
        }
        Ok(d)
    }
    pub fn same_unit(&mut self) -> bool {
        self.io.identity().is_ok_and(|id| id == self.id)
    }

    pub fn snapshot(&mut self) -> Value {
        let controls = (self.model.read)(&mut self.io);
        let battery = self
            .io
            .call(0x1004, 1, &[])
            .ok()
            .map(|b| b[0])
            .filter(|n| *n <= 100);
        json!({"id":self.id,"name":self.model.name,"kind":self.model.kind,"transport":self.io.transport,"connected":true,"controls":controls,"battery":battery,"info":{"Protocol":"HID++"}})
    }
    pub fn set(&mut self, key: &str, v: &Value) -> io::Result<Value> {
        if !self.io.name()?.eq_ignore_ascii_case(self.model.name) || self.io.identity()? != self.id
        {
            return Err(io::Error::other("Device changed"));
        }
        let before = (self.model.read)(&mut self.io);
        let ctl = before
            .iter()
            .find(|c| c["id"] == key)
            .ok_or_else(|| io::Error::other("Control unavailable"))?;
        if !crate::devices::accepts(ctl, v) {
            return Err(io::Error::other("Value outside current capabilities"));
        }
        if ctl["value"] != *v {
            (self.model.write)(&mut self.io, key, v)?;
        }
        let after = self.snapshot();
        if !after["controls"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == key && c["value"] == *v)
        {
            return Err(io::Error::other(
                "Hardware readback did not confirm the change",
            ));
        }
        Ok(after)
    }
}
pub fn discover(listen: bool) -> io::Result<Vec<Device>> {
    let mut devices = vec![];
    let mut denied = false;
    let nodes = match fs::read_dir("/sys/class/hidraw") {
        Ok(v) => v,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(devices),
        Err(e) => return Err(e),
    };
    for item in nodes.flatten() {
        let path = item.path().join("device");
        let props = fs::read_to_string(path.join("uevent")).unwrap_or_default();
        let id = props
            .lines()
            .find_map(|s| s.strip_prefix("HID_ID="))
            .unwrap_or("");
        let name = props
            .lines()
            .find_map(|s| s.strip_prefix("HID_NAME="))
            .unwrap_or("");
        // BlueZ's first UHID connection may precede the Device Information
        // Service query and report zero IDs. Still require a registered name,
        // the HID++ report descriptor and a successful on-device identity read.
        let bt = id.starts_with("0005:0000046D:")
            || id == "0005:00000000:00000000"
                && MODELS.iter().any(|m| m.name.eq_ignore_ascii_case(name));
        if !bt && id != "0003:0000046D:0000C548" {
            continue;
        }
        let desc = fs::read(path.join("report_descriptor")).unwrap_or_default();
        if !desc.windows(2).any(|p| p == [0x85, 0x11]) {
            continue;
        }
        let dev = PathBuf::from("/dev").join(item.file_name());
        for slot in if bt { 255..=255 } else { 1..=6 } {
            let mut ep = match Endpoint::open(&dev, slot, bt) {
                Ok(e) => e,
                Err(e) => {
                    denied |= e.kind() == io::ErrorKind::PermissionDenied;
                    break;
                }
            };
            if !listen {
                ep.software_id = 7;
            }
            let Ok(name) = ep.name() else { continue };
            let Some(model) = MODELS
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(name.trim()))
            else {
                continue;
            };
            let Ok(id) = ep.identity() else { continue };
            if let Some(i) = devices.iter().position(|d: &Device| d.id == id) {
                if !bt {
                    continue;
                }
                devices.remove(i);
            }
            devices.push(Device { io: ep, model, id });
        }
    }
    if devices.is_empty() && denied {
        return Err(io::Error::other(
            "Logitech HID access denied. Check the Periphon udev rule.",
        ));
    }
    Ok(devices)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_endpoint(file: File) -> Endpoint {
        Endpoint {
            software_id: 9,
            file,
            slot: 3,
            features: HashMap::new(),
            transport: "Logi Bolt",
            location: String::new(),
            pressed: false,
            ring_edges: vec![],
            ring_index: None,
        }
    }

    #[test]
    fn bolt_discovery_accepts_a_late_wake_reply() {
        use std::os::{fd::OwnedFd, unix::net::UnixDatagram};

        let (client, receiver) = UnixDatagram::pair().unwrap();
        client.set_nonblocking(true).unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut ep = test_endpoint(File::from(OwnedFd::from(client)));
        let fixture = thread::spawn(move || {
            let mut msg = [0; 20];
            for (index, function, data) in [
                (0, 0, &[5u8][..]),
                (5, 0, &[9][..]),
                (5, 1, &b"MX Keys S"[..]),
            ] {
                receiver.recv(&mut msg).unwrap();
                assert_eq!(msg[..4], [0x11, 3, index, function << 4 | 9]);
                if index == 0 {
                    assert_eq!(msg[4..6], [0, 5]);
                    thread::sleep(Duration::from_millis(1100));
                }
                msg[4..4 + data.len()].copy_from_slice(data);
                receiver.send(&msg).unwrap();
            }
        });
        assert_eq!(ep.name().unwrap(), "MX Keys S");
        fixture.join().unwrap();
    }

    #[test]
    fn ring_emits_on_rising_edge_for_its_slot_and_feature_only() {
        let mut d = test_endpoint(File::open("/dev/null").unwrap());
        d.ring_index = Some(13);
        for msg in [
            [17, 1, 13, 0, 1, 160, 0, 0],
            [17, 3, 14, 0, 1, 160, 0, 0],
            [17, 3, 13, 9, 1, 160, 0, 0],
        ] {
            d.notification(&msg);
            assert!(d.ring_edges.is_empty());
        }
        let press = [17, 3, 13, 0, 1, 160, 0, 0];
        d.notification(&press);
        assert_eq!(std::mem::take(&mut d.ring_edges), vec![true]);
        d.notification(&press);
        assert!(d.ring_edges.is_empty());
        d.notification(&[17, 3, 13, 0, 0, 0, 0, 0]);
        d.notification(&press);
        assert_eq!(d.ring_edges, vec![false, true]);
    }
}
