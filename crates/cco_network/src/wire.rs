//! Length-prefixed JSON over a single nonblocking TCP stream.
use super::{Failure, Packet};
use std::{
    io::{ErrorKind, Read, Write},
    net::TcpStream,
};

/// Maximum body size. Receive storage is never allocated from an unchecked length.
const LIMIT: usize = 16 * 1024;

/// At most one outgoing packet and one partial incoming packet are buffered.
pub(super) struct Wire {
    stream: TcpStream,
    input: Vec<u8>,
    output: Vec<u8>,
    written: usize,
}

impl Wire {
    /// Configure an accepted or connected socket for frame-loop polling.
    pub fn new(stream: TcpStream) -> Result<Self, Failure> {
        stream.set_nonblocking(true)?;
        stream.set_nodelay(true)?;
        Ok(Self {
            stream,
            input: Vec::new(),
            output: Vec::new(),
            written: 0,
        })
    }

    /// True when another message can be queued without growing a backlog.
    pub fn idle(&self) -> bool {
        self.output.is_empty()
    }

    /// Queue a single bounded message.
    pub fn send(&mut self, packet: &Packet) -> Result<(), Failure> {
        if !self.idle() {
            return Err(Failure::Invalid("outbound queue busy"));
        }
        let bytes = serde_json::to_vec(packet)?;
        if bytes.len() > LIMIT {
            return Err(Failure::Invalid("message too large"));
        }
        self.output
            .extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        self.output.extend_from_slice(&bytes);
        self.flush()
    }

    /// Preserve partial writes, including across would-block boundaries.
    pub fn flush(&mut self) -> Result<(), Failure> {
        while self.written < self.output.len() {
            match self.stream.write(&self.output[self.written..]) {
                Ok(0) => return Err(Failure::Disconnected),
                Ok(n) => self.written += n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            }
        }
        self.output.clear();
        self.written = 0;
        Ok(())
    }

    /// Read exactly one packet, leaving later frames in the TCP receive window.
    pub fn receive(&mut self) -> Result<Option<Packet>, Failure> {
        let mut chunk = [0u8; 4096];
        loop {
            let needed = if self.input.len() < 4 {
                4
            } else {
                let len = u32::from_be_bytes(self.input[..4].try_into().unwrap()) as usize;
                if !(1..=LIMIT).contains(&len) {
                    return Err(Failure::Invalid("invalid message length"));
                }
                len + 4
            };
            let remaining = needed - self.input.len();
            if remaining == 0 {
                let packet = serde_json::from_slice(&self.input[4..])?;
                self.input.clear();
                return Ok(Some(packet));
            }
            let count = remaining.min(chunk.len());
            match self.stream.read(&mut chunk[..count]) {
                Ok(0) => return Err(Failure::Disconnected),
                Ok(n) => self.input.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(None),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            }
        }
    }
}
