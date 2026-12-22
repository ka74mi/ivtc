use std::io::{self, Read};

pub fn read_frame<R: Read>(reader: &mut R, buf: &mut [u8]) -> io::Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    if filled == buf.len() {
        Ok(true)
    } else if filled == 0 {
        Ok(false)
    } else {
        Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!(
                "最後のフレームが途中で終わっています ({filled} / {} バイト)",
                buf.len()
            ),
        ))
    }
}
