//! 받아쓰기 앱이 로컬 소켓으로 보낸 최종 문장을 받는다.

use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, ErrorKind},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, PermissionsExt},
        net::UnixDatagram,
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const MAX_CHARS: usize = 240;
const MAX_BYTES: usize = MAX_CHARS * 4;
const STOP_CHECK: Duration = Duration::from_secs(1);

pub fn default_directory() -> io::Result<PathBuf> {
    Ok(std::env::home_dir()
        .ok_or_else(|| io::Error::other("사용자 홈 폴더를 찾을 수 없습니다."))?
        .join("Library/Caches/local.mac-input-scenes"))
}

/// Receives commands until dropped. Dropping waits for the thread so that the
/// socket and its lock are free for the next receiver.
pub struct Inbox {
    path: PathBuf,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Inbox {
    /// `on_text` runs on the receiver thread. Another live receiver makes this
    /// fail with `ErrorKind::WouldBlock`.
    pub fn listen(directory: &Path, on_text: impl Fn(String) + Send + 'static) -> io::Result<Self> {
        match DirBuilder::new().mode(0o700).create(directory) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let metadata = fs::symlink_metadata(directory)?;
        if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::other(
                "받아쓰기 연결 폴더는 사용자 전용이어야 합니다.",
            ));
        }

        // Hold the lock for the lifetime of the receiver so a second launch
        // cannot remove the live socket. A crash leaves only a stale path.
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("dictation.lock"))?;
        lock.try_lock()?;
        let path = directory.join("dictation.sock");
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_socket() => fs::remove_file(&path)?,
            Ok(_) => return Err(io::Error::other("받아쓰기 소켓 경로가 사용 중입니다.")),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let socket = UnixDatagram::bind(&path)?;
        socket.set_read_timeout(Some(STOP_CHECK))?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let socket_path = path.clone();
        let thread = thread::Builder::new()
            .name("dictation-inbox".into())
            .spawn(move || {
                let mut packet = [0; MAX_BYTES + 1];
                while !stop.load(Ordering::SeqCst) {
                    match socket.recv(&mut packet) {
                        Ok(n) => {
                            if let Some(text) = command_text(&packet[..n]) {
                                on_text(text.to_owned());
                            }
                        }
                        Err(error)
                            if matches!(
                                error.kind(),
                                ErrorKind::Interrupted
                                    | ErrorKind::WouldBlock
                                    | ErrorKind::TimedOut
                            ) => {}
                        Err(error) => {
                            eprintln!("Dictation receiver: {error}");
                            break;
                        }
                    }
                }
                let _ = fs::remove_file(socket_path);
                drop(lock);
            })?;
        Ok(Self {
            path,
            stopping,
            thread: Some(thread),
        })
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        // A blank packet wakes the receiver and is ignored as a command; the read timeout covers a missing path.
        if let Ok(socket) = UnixDatagram::unbound() {
            let _ = socket.send_to(b" ", &self.path);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn command_text(packet: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(packet).ok()?.trim();
    (packet.len() <= MAX_BYTES && !text.is_empty() && text.chars().count() <= MAX_CHARS)
        .then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn accepts_complete_korean_commands_and_rejects_invalid_packets() {
        assert_eq!(
            command_text("  설정 화면으로 이동.  ".as_bytes()),
            Some("설정 화면으로 이동.")
        );
        for packet in [
            b" ".as_slice(),
            &[0xff],
            "가".repeat(MAX_CHARS + 1).as_bytes(),
            &vec![b' '; MAX_BYTES + 1],
        ] {
            assert_eq!(command_text(packet), None);
        }
    }

    #[test]
    fn allows_one_receiver_and_releases_the_socket_on_drop() {
        let directory = std::env::temp_dir().join(format!("scenes-inbox-{}", std::process::id()));
        for _ in 0..2 {
            let (send, receive) = mpsc::channel();
            let inbox = Inbox::listen(&directory, move |text| send.send(text).unwrap()).unwrap();
            let second = Inbox::listen(&directory, |_| {});
            assert_eq!(second.err().unwrap().kind(), ErrorKind::WouldBlock);
            UnixDatagram::unbound()
                .unwrap()
                .send_to("홈으로".as_bytes(), directory.join("dictation.sock"))
                .unwrap();
            assert_eq!(
                receive.recv_timeout(Duration::from_secs(5)).unwrap(),
                "홈으로"
            );
            drop(inbox);
            assert!(!directory.join("dictation.sock").exists());
        }
        fs::remove_dir_all(directory).unwrap();
    }
}
