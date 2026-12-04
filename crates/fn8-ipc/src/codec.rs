//! JSON-line framing with a hard line limit.

use std::io::{self, Read};

use serde::{Serialize, de::DeserializeOwned};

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
        Self {
            reader,
            pending: Vec::new(),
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

/// Serializes one message as a JSON line, `\n` included. Fails if the line exceeds the limit.
pub(crate) fn encode<T: Serialize>(message: &T) -> Result<Vec<u8>, IpcError> {
    let mut bytes =
        serde_json::to_vec(message).map_err(|e| IpcError::InvalidMessage(e.to_string()))?;
    bytes.push(b'\n');
    if bytes.len() > MAX_LINE_BYTES {
        return Err(IpcError::LineTooLong {
            max: MAX_LINE_BYTES,
        });
    }
    Ok(bytes)
}

/// Parses one line (without `\n`) as a message.
pub(crate) fn decode<T: DeserializeOwned>(line: &[u8]) -> Result<T, IpcError> {
    serde_json::from_slice(line).map_err(|e| IpcError::InvalidMessage(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Endless bytes without a newline, then one short line.
    struct Flood {
        left: usize,
        tail: &'static [u8],
    }

    impl Read for Flood {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.left > 0 {
                let n = buf.len().min(self.left);
                buf[..n].fill(b'x');
                self.left -= n;
                return Ok(n);
            }
            let n = buf.len().min(self.tail.len());
            buf[..n].copy_from_slice(&self.tail[..n]);
            self.tail = &self.tail[n..];
            Ok(n)
        }
    }

    #[test]
    fn huge_line_uses_bounded_memory_and_next_line_arrives() {
        let mut reader = LineReader::new(Flood {
            left: 50 * 1024 * 1024,
            tail: b"\n{\"ok\":1}\n",
        });
        assert!(matches!(
            reader.read_line(),
            Err(IpcError::LineTooLong {
                max: MAX_LINE_BYTES
            })
        ));
        assert!(
            reader.pending.capacity() <= 2 * (MAX_LINE_BYTES + READ_CHUNK),
            "buffer grew to {} bytes",
            reader.pending.capacity()
        );
        assert_eq!(reader.read_line().unwrap().unwrap(), b"{\"ok\":1}");
        assert_eq!(reader.read_line().unwrap(), None);
    }

    #[test]
    fn line_at_limit_passes_and_one_byte_more_fails() {
        let mut data = vec![b'a'; MAX_LINE_BYTES - 1];
        data.push(b'\n');
        data.extend(vec![b'b'; MAX_LINE_BYTES]);
        data.push(b'\n');
        let mut reader = LineReader::new(&data[..]);
        assert_eq!(
            reader.read_line().unwrap().unwrap().len(),
            MAX_LINE_BYTES - 1
        );
        assert!(matches!(
            reader.read_line(),
            Err(IpcError::LineTooLong { .. })
        ));
        assert_eq!(reader.read_line().unwrap(), None);
    }
}
