//! What a program did to its store, in order. Written by trace.c.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Create { inode: u64, name: String },
    /// An existing file is opened to be written.
    Open { inode: u64, name: String },
    Resize { inode: u64, size: usize },
    Write { inode: u64, at: usize, data: Vec<u8> },
    /// The content of a file is on the disk.
    SyncFile { inode: u64 },
    /// The names in the directory are on the disk.
    SyncNames,
    Rename { from: String, to: String },
    Remove { name: String },
    /// A reply that is about to be sent.
    Reply(String),
}

/// A trace ends where the program was killed, which may be inside an entry.
pub fn parse(mut bytes: &[u8]) -> Result<Vec<Event>, String> {
    const HEAD: usize = 1 + 8 * 5;
    let mut events = Vec::new();
    while bytes.len() >= HEAD {
        let number = |i: usize| u64::from_le_bytes(bytes[1 + 8 * i..9 + 8 * i].try_into().unwrap());
        let (kind, inode, at) = (bytes[0], number(0), number(1) as usize);
        let (one, two, size) = (number(2) as usize, number(3) as usize, number(4) as usize);
        let Some(body) = bytes[HEAD..].get(..one + two + size) else { break };
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).map_err(|_| "a name or reply is not UTF-8".to_string());
        let (name, data) = (text(&body[..one])?, &body[one + two..]);
        events.push(match kind {
            b'C' => Event::Create { inode, name },
            b'O' => Event::Open { inode, name },
            b'T' => Event::Resize { inode, size: at },
            b'W' => Event::Write { inode, at, data: data.to_vec() },
            b'S' => Event::SyncFile { inode },
            b'D' => Event::SyncNames,
            b'R' => Event::Rename { from: name, to: text(&body[one..one + two])? },
            b'U' => Event::Remove { name },
            b'P' => Event::Reply(text(data)?),
            other => return Err(format!("unknown entry {other}")),
        });
        bytes = &bytes[HEAD + one + two + size..];
    }
    Ok(events)
}
