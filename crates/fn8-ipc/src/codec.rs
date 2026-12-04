use std::io::{self, Read};

use fn8_types::ipc::{Event, Request};

use crate::{IpcError, MAX_LINE_BYTES};

const READ_CHUNK: usize = 4096;

/// Reads `\n`-delimited lines from a byte stream with a hard upper bound of [`MAX_LINE_BYTES`].
pub(crate) struct LineReader<R> {
    reader: R,
    pending: Vec<u8>,
    discarding: bool,
}

impl<R: Read> LineReader<R> {
    pub(crate) fn new(reader: R) -> Self {
        Self::with_pending(reader, Vec::new())
    }

    pub(crate) fn with_pending(reader: R, pending: Vec<u8>) -> Self {
        Self {
            reader,
            pending,
            discarding: false,
        }
    }

    /// Reads the next line (without trailing `\n` or `\r\n`).
    ///
    /// Returns `Ok(None)` on clean EOF. Lines longer than [`MAX_LINE_BYTES`] are discarded
    /// without unbounded allocation and yield `Err(IpcError::LineTooLong)` while keeping the
    /// stream aligned for subsequent lines.
    pub(crate) fn read_line(&mut self) -> Result<Option<Vec<u8>>, IpcError> {
        let mut chunk = [0u8; READ_CHUNK];
        loop {
            if let Some(nl_pos) = self.pending.iter().position(|&b| b == b'\n') {
                let too_long = self.discarding || nl_pos >= MAX_LINE_BYTES;
                let line = if too_long {
                    self.pending.drain(..=nl_pos);
                    Vec::new()
                } else {
                    let mut line: Vec<u8> = self.pending.drain(..=nl_pos).collect();
                    line.pop(); // remove '\n'
                    if line.last() == Some(&b'\r') {
                        line.pop();
                    }
                    line
                };
                self.discarding = false;
                if too_long {
                    return Err(IpcError::LineTooLong {
                        max: MAX_LINE_BYTES,
                    });
                }
                return Ok(Some(line));
            }

            if self.pending.len() >= MAX_LINE_BYTES {
                // Drop buffered prefix immediately so memory never grows past ~68 KiB.
                self.pending.clear();
                self.discarding = true;
            }

            let n = match self.reader.read(&mut chunk) {
                Ok(0) => {
                    if self.discarding {
                        self.discarding = false;
                        return Err(IpcError::LineTooLong {
                            max: MAX_LINE_BYTES,
                        });
                    }
                    if !self.pending.is_empty() {
                        self.pending.clear();
                        return Err(IpcError::InvalidMessage(
                            "unexpected EOF before newline".to_string(),
                        ));
                    }
                    return Ok(None);
                }
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(IpcError::Io(e)),
            };

            if self.discarding {
                if let Some(nl_pos) = chunk[..n].iter().position(|&b| b == b'\n') {
                    self.discarding = false;
                    self.pending.extend_from_slice(&chunk[nl_pos + 1..n]);
                    return Err(IpcError::LineTooLong {
                        max: MAX_LINE_BYTES,
                    });
                }
            } else {
                self.pending.extend_from_slice(&chunk[..n]);
            }
        }
    }
}

pub(crate) fn encode_request(req: &Request) -> Result<Vec<u8>, IpcError> {
    finish_encoded(serde_json::to_vec(req).map_err(|e| IpcError::InvalidMessage(e.to_string()))?)
}

pub(crate) fn encode_event(event: &Event) -> Result<Vec<u8>, IpcError> {
    finish_encoded(serde_json::to_vec(event).map_err(|e| IpcError::InvalidMessage(e.to_string()))?)
}

fn finish_encoded(mut bytes: Vec<u8>) -> Result<Vec<u8>, IpcError> {
    bytes.push(b'\n');
    if bytes.len() > MAX_LINE_BYTES {
        return Err(IpcError::LineTooLong {
            max: MAX_LINE_BYTES,
        });
    }
    Ok(bytes)
}

pub(crate) fn decode_request(line: &[u8]) -> Result<Request, IpcError> {
    let s = std::str::from_utf8(line)
        .map_err(|e| IpcError::InvalidMessage(format!("invalid UTF-8: {e}")))?;
    serde_json::from_str(s).map_err(|e| IpcError::InvalidMessage(e.to_string()))
}

pub(crate) fn decode_event(line: &[u8]) -> Result<Event, IpcError> {
    let s = std::str::from_utf8(line)
        .map_err(|e| IpcError::InvalidMessage(format!("invalid UTF-8: {e}")))?;
    serde_json::from_str(s).map_err(|e| IpcError::InvalidMessage(e.to_string()))
}
