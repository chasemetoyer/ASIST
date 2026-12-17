//! A login shell in a PTY, relayed over a websocket to xterm.js in the page.
//! Text frames carry keystrokes; a JSON `{"type":"resize","cols":N,"rows":N}` frame resizes.
use crate::server::Shared;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::Response;
use futures::{SinkExt, StreamExt};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde::Deserialize;
use std::io::{Read, Write};
use std::path::PathBuf;

#[derive(Deserialize)]
pub struct TerminalQuery {
    project: Option<String>,
}

pub async fn upgrade(ws: WebSocketUpgrade, State(state): State<Shared>, Query(q): Query<TerminalQuery>) -> Response {
    let cwd = q
        .project
        .and_then(|id| state.store.get_project(&id).ok().flatten())
        .map(|p| PathBuf::from(p.path))
        .filter(|p| p.is_dir())
        .or_else(dirs::home_dir);
    ws.on_upgrade(move |socket| relay(socket, cwd))
}

async fn relay(socket: WebSocket, cwd: Option<PathBuf>) {
    let (mut sink, mut stream) = socket.split();
    let pty = match native_pty_system().openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 }) {
        Ok(pty) => pty,
        Err(e) => {
            let _ = sink.send(Message::Text(format!("\r\nMROS could not open a terminal: {e}\r\n").into())).await;
            return;
        }
    };
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let mut cmd = CommandBuilder::new(shell);
    cmd.arg("-l");
    cmd.env("TERM", "xterm-256color");
    if let Some(dir) = cwd {
        cmd.cwd(dir);
    }
    let mut child = match pty.slave.spawn_command(cmd) {
        Ok(child) => child,
        Err(e) => {
            let _ = sink.send(Message::Text(format!("\r\nMROS could not start a shell: {e}\r\n").into())).await;
            return;
        }
    };
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().expect("pty reader");
    let mut writer = pty.master.take_writer().expect("pty writer");
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(64);
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.blocking_send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let to_page = tokio::spawn(async move {
        while let Some(bytes) = rx.recv().await {
            if sink.send(Message::Binary(bytes.into())).await.is_err() {
                break;
            }
        }
    });
    while let Some(Ok(message)) = stream.next().await {
        match message {
            Message::Text(text) => {
                let text = text.to_string();
                if let Some(size) = resize_request(&text) {
                    let _ = pty.master.resize(size);
                } else if writer.write_all(text.as_bytes()).is_err() {
                    break;
                }
            }
            Message::Binary(bytes) => {
                if writer.write_all(&bytes).is_err() {
                    break;
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    let _ = child.kill();
    to_page.abort();
}

fn resize_request(text: &str) -> Option<PtySize> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    if value.get("type")?.as_str()? != "resize" {
        return None;
    }
    let cols = value.get("cols")?.as_u64()?.clamp(2, 1000) as u16;
    let rows = value.get("rows")?.as_u64()?.clamp(2, 1000) as u16;
    Some(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_well_formed_resize_frames_resize() {
        let size = resize_request(r#"{"type":"resize","cols":120,"rows":40}"#).unwrap();
        assert_eq!((size.cols, size.rows), (120, 40));
        assert!(resize_request("ls -la\r").is_none());
        assert!(resize_request(r#"{"type":"input","cols":1,"rows":1}"#).is_none());
    }
}
