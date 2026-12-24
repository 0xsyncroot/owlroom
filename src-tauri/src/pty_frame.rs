//! Terminal output on its way to the webview, as raw bytes.
//!
//! Frame: one byte kind, eight bytes little-endian offset, then the bytes.
//! The offset counts what the process has printed so far, up to and including
//! this frame. An exit frame carries the exit code there instead, -1 when it
//! is unknown.

use claudette::claude_sessions::{OutSink, PtyOut, out_channel};
use tauri::Runtime;
use tauri::ipc::{
    Channel, CommandArg, CommandItem, InvokeError, InvokeResponseBody, JavaScriptChannelId,
};

pub(crate) type OutputChannel = Channel<InvokeResponseBody>;

/// The optional `on_output` argument of a terminal command. Tauri takes a
/// channel only as a required argument.
#[derive(Default)]
pub struct OnOutput(pub(crate) Option<OutputChannel>);

impl<'de, R: Runtime> CommandArg<'de, R> for OnOutput {
    fn from_command(command: CommandItem<'de, R>) -> Result<Self, InvokeError> {
        let (name, key) = (command.name, command.key);
        let webview = command.message.webview();
        let id: Option<JavaScriptChannelId> = serde::Deserialize::deserialize(command)
            .map_err(|e| tauri::Error::InvalidArgs(name, key, e))?;
        Ok(Self(id.map(|id| id.channel_on(webview))))
    }
}

const DATA: u8 = 0;
const SNAPSHOT: u8 = 1;
const SNAPSHOT_RESET: u8 = 2;
const EXIT: u8 = 3;

fn frame(kind: u8, position: [u8; 8], bytes: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(9 + bytes.len());
    frame.push(kind);
    frame.extend_from_slice(&position);
    frame.extend_from_slice(bytes);
    frame
}

pub(crate) fn data(offset: u64, bytes: &[u8]) -> Vec<u8> {
    frame(DATA, offset.to_le_bytes(), bytes)
}

pub(crate) fn snapshot(offset: u64, bytes: &[u8], reset: bool) -> Vec<u8> {
    let kind = if reset { SNAPSHOT_RESET } else { SNAPSHOT };
    frame(kind, offset.to_le_bytes(), bytes)
}

pub(crate) fn exit(code: Option<i64>) -> Vec<u8> {
    frame(EXIT, code.unwrap_or(-1).to_le_bytes(), &[])
}

/// `None` for what is not terminal output.
fn of(out: &PtyOut) -> Option<Vec<u8>> {
    Some(match out {
        PtyOut::Snapshot {
            offset,
            bytes,
            reset,
            ..
        } => snapshot(*offset, bytes, *reset),
        PtyOut::Data { offset, bytes, .. } => data(*offset, bytes),
        PtyOut::Exit { code, .. } => exit(code.map(i64::from)),
        PtyOut::Chat(_) => return None,
    })
}

/// Send one frame. False once the window that opened the channel is gone.
pub(crate) fn send(channel: &OutputChannel, frame: Vec<u8>) -> bool {
    channel.send(InvokeResponseBody::Raw(frame)).is_ok()
}

/// A sink for one Claude session shown in this window.
pub(crate) fn sink_for(channel: OutputChannel) -> OutSink {
    let (sink, mut out) = out_channel();
    tauri::async_runtime::spawn(async move {
        while let Some(message) = out.recv().await {
            if let Some(frame) = of(&message)
                && !send(&channel, frame)
            {
                break;
            }
        }
    });
    sink
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A channel whose frames land in a list.
    pub(crate) fn recording_channel() -> (OutputChannel, Arc<Mutex<Vec<Vec<u8>>>>) {
        let frames: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
        let sink = frames.clone();
        let channel = Channel::new(move |body| {
            let InvokeResponseBody::Raw(frame) = body else {
                panic!("terminal output must not be sent as JSON");
            };
            sink.lock().unwrap().push(frame);
            Ok(())
        });
        (channel, frames)
    }

    #[test]
    fn frames_have_the_agreed_layout() {
        assert_eq!(data(258, b"hi"), [0, 2, 1, 0, 0, 0, 0, 0, 0, b'h', b'i']);
        assert_eq!(snapshot(1, b"x", false)[0], 1);
        assert_eq!(snapshot(1, b"x", true)[0], 2);
        assert_eq!(exit(Some(3)), [3, 3, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(exit(None)[1..], (-1i64).to_le_bytes());
    }

    #[tokio::test]
    async fn a_session_reaches_the_window_in_order() {
        let (channel, frames) = recording_channel();
        let sink = sink_for(channel);
        for out in [
            PtyOut::Snapshot {
                pty_id: 7,
                offset: 2,
                bytes: b"ab".as_slice().into(),
                reset: false,
            },
            PtyOut::Data {
                pty_id: 7,
                offset: 3,
                bytes: b"c".as_slice().into(),
            },
            PtyOut::Exit {
                pty_id: 7,
                code: Some(0),
                stopped_by: None,
            },
        ] {
            sink.send(out).await.unwrap();
        }
        for _ in 0..200 {
            if frames.lock().unwrap().len() == 3 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let kinds: Vec<u8> = frames.lock().unwrap().iter().map(|f| f[0]).collect();
        assert_eq!(kinds, [1, 0, 3]);
    }
}
