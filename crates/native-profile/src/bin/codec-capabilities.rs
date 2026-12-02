//! Read-only AVDTP endpoint inventory for local hardware diagnostics.
#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use native_profile::{Channel, L2capLink, windows::WindowsLink};
    use std::io;
    let mut link = WindowsLink::connect()?;
    let result = (|| {
        link.open(Channel::Signalling)?;
        let mut source =
            bt_avdtp::Source::new(1).map_err(|e| io::Error::other(format!("Source: {e:?}")))?;
        // Use the same protocol module as playback; keep all reports address-free.
        let request = source
            .discover()
            .map_err(|e| io::Error::other(format!("Discover: {e:?}")))?;
        let mut reply = [0; 895];
        link.send(Channel::Signalling, &request)?;
        let length = link.receive(Channel::Signalling, &mut reply)?;
        let sinks = source
            .discovered(&reply[..length])
            .map_err(|e| io::Error::other(format!("Discover reply: {e:?}")))?;
        for sink in sinks {
            let request = source
                .get_capabilities(sink)
                .map_err(|e| io::Error::other(format!("Capabilities request: {e:?}")))?;
            link.send(Channel::Signalling, &request)?;
            let mut matched = None;
            for _ in 0..16 {
                let length = link.receive(Channel::Signalling, &mut reply)?;
                if length >= 2
                    && reply[0] & 3 != 0
                    && reply[0] >> 4 == request[0] >> 4
                    && reply[1] == request[1]
                {
                    matched = Some(length);
                    break;
                }
                if let Some(answer) = source
                    .answer_stream_command(&reply[..length])
                    .map_err(|e| io::Error::other(format!("Incoming signal: {e:?}")))?
                {
                    link.send(Channel::Signalling, &answer)?;
                }
            }
            let length =
                matched.ok_or_else(|| io::Error::other("No matching capabilities reply"))?;
            let caps = source
                .capabilities(&reply[..length])
                .map_err(|e| io::Error::other(format!("Capabilities reply: {e:?}")))?;
            for cap in caps.iter().filter(|c| c.category == 7) {
                println!("Audio endpoint {sink}: codec capability {:02x?}", cap.bytes);
            }
        }

        Ok(())
    })();
    let closed = link.close(Channel::Signalling);
    result.and(closed)
}
#[cfg(not(windows))]
fn main() {}
