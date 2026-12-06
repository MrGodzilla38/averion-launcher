//! Discord Rich Presence through Discord's local IPC socket.
//!
//! Discord must be running for anything to appear: a missing Discord, a
//! missing application id or a broken connection is silently ignored. All
//! socket I/O happens on one worker thread, so presence never delays the UI.

use crate::config::env;
use discord_rich_presence::{DiscordIpc, DiscordIpcClient, activity};
use std::{
    sync::mpsc::{self, Receiver, Sender},
    thread::JoinHandle,
};

/// What the launcher currently presents on Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scene {
    Launcher,
    Game(&'static str),
}

enum Command {
    Update(Option<Scene>),
    Shutdown,
}

/// Owns the Discord IPC connection behind a worker thread. Every method is a
/// non-blocking channel send, so presence adds no latency to the UI.
#[derive(Default)]
pub(crate) struct Presence {
    commands: Option<Sender<Command>>,
    worker: Option<JoinHandle<()>>,
}

impl Presence {
    /// Spawns the worker on first use and applies `scene` immediately.
    pub(crate) fn start(&mut self, scene: Option<Scene>) {
        if self.commands.is_none()
            && let Some(client_id) = client_id()
        {
            let (commands, worker_commands) = mpsc::channel();
            match std::thread::Builder::new()
                .name("discord-presence".into())
                .spawn(move || run(client_id, worker_commands))
            {
                Ok(worker) => {
                    self.worker = Some(worker);
                    self.commands = Some(commands);
                }
                Err(_) => return,
            }
        }
        self.update(scene);
    }

    /// Applies the latest scene without waiting for Discord; `None` clears
    /// the activity. Nothing happens until `start` has spawned the worker.
    pub(crate) fn update(&self, scene: Option<Scene>) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(Command::Update(scene));
        }
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        if let Some(commands) = self.commands.take() {
            let _ = commands.send(Command::Shutdown);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn client_id() -> Option<String> {
    // Resolved like the Microsoft sign-in client ID: the process environment
    // wins over the embedded `.env`, the embedded `.env` over the build-time
    // default. Without an ID the launcher never connects to Discord.
    env::client_id(env::DISCORD_CLIENT_ID)
        .or_else(|| option_env!("AVERION_DISCORD_CLIENT_ID").map(str::to_owned))
        .filter(|id| !id.is_empty())
}

fn run(client_id: String, commands: Receiver<Command>) {
    let mut client: Option<DiscordIpcClient> = None;
    while let Ok(command) = commands.recv() {
        match command {
            Command::Update(scene) => update(&mut client, &client_id, scene),
            Command::Shutdown => break,
        }
    }
    // Closing the socket already clears the activity on Discord's side;
    // clearing first makes the launcher's exit explicit.
    if let Some(mut client) = client.take() {
        let _ = client.clear_activity();
        let _ = client.close();
    }
}

fn update(client: &mut Option<DiscordIpcClient>, client_id: &str, scene: Option<Scene>) {
    let Some(scene) = scene else {
        // Never opened a connection, so there is nothing to clear.
        if let Some(active) = client.as_mut() {
            let _ = active.clear_activity();
        }
        return;
    };
    // Two attempts so a Discord restart while the launcher idles heals on
    // the next update instead of losing presence until the following event.
    for _ in 0..2 {
        if client.is_none() {
            let mut fresh = DiscordIpcClient::new(client_id);
            if fresh.connect().is_err() {
                return;
            }
            *client = Some(fresh);
        }
        let Some(active) = client.as_mut() else {
            return;
        };
        if active.set_activity(payload(&scene)).is_ok() {
            return;
        }
        if let Some(mut broken) = client.take() {
            let _ = broken.close();
        }
    }
}

fn payload(scene: &Scene) -> activity::Activity<'_> {
    match scene {
        Scene::Launcher => activity::Activity::new().state("Ready to play"),
        Scene::Game(version) => activity::Activity::new()
            .details(format!("Minecraft {version}"))
            .state("Fabric Loader · Averion Client"),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        os::unix::net::UnixListener,
        time::Duration,
    };

    /// Reads one framed IPC message: little-endian opcode and payload length.
    fn receive(stream: &mut impl Read) -> (u32, serde_json::Value) {
        let mut header = [0u8; 8];
        stream.read_exact(&mut header).unwrap();
        let opcode = u32::from_le_bytes(header[..4].try_into().unwrap());
        let length = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        let mut payload = vec![0; length];
        stream.read_exact(&mut payload).unwrap();
        (opcode, serde_json::from_slice(&payload).unwrap())
    }

    fn send(stream: &mut impl Write, opcode: u32, payload: &serde_json::Value) {
        let bytes = payload.to_string().into_bytes();
        stream.write_all(&opcode.to_le_bytes()).unwrap();
        stream
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .unwrap();
        stream.write_all(&bytes).unwrap();
    }

    #[test]
    fn worker_handshakes_sets_the_activity_and_clears_it_on_shutdown() {
        let base = tempfile::tempdir().unwrap();
        let listener = UnixListener::bind(base.path().join("discord-ipc-0")).unwrap();
        listener.set_nonblocking(true).unwrap();
        // The crate only locates Discord through these variables, and no other
        // test or module in this process reads them.
        let previous_xdg = std::env::var_os("XDG_RUNTIME_DIR");
        let previous_id = std::env::var_os(env::DISCORD_CLIENT_ID);
        unsafe {
            std::env::set_var("XDG_RUNTIME_DIR", base.path());
            std::env::set_var(env::DISCORD_CLIENT_ID, "123456789012345678");
        }

        let mut presence = Presence::default();
        presence.start(Some(Scene::Launcher));

        let mut attempts = 0;
        let (mut stream, _) = loop {
            match listener.accept() {
                Ok(accepted) => break accepted,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    attempts += 1;
                    assert!(attempts < 500, "presence worker never connected");
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("accept failed: {error}"),
            }
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();

        let (opcode, handshake) = receive(&mut stream);
        assert_eq!(opcode, 0);
        assert_eq!(handshake["client_id"], "123456789012345678");
        // The handshake blocks until Discord answers READY.
        send(
            &mut stream,
            1,
            &serde_json::json!({"cmd": "DISPATCH", "evt": "READY", "data": {}}),
        );

        let (opcode, activity) = receive(&mut stream);
        assert_eq!(opcode, 1);
        assert_eq!(activity["cmd"], "SET_ACTIVITY");
        assert_eq!(activity["args"]["activity"]["state"], "Ready to play");

        // Dropping the presence sends Shutdown: clear first, then close.
        drop(presence);
        let (opcode, cleared) = receive(&mut stream);
        assert_eq!(opcode, 1);
        assert!(cleared["args"]["activity"].is_null());

        unsafe {
            match previous_xdg {
                Some(value) => std::env::set_var("XDG_RUNTIME_DIR", value),
                None => std::env::remove_var("XDG_RUNTIME_DIR"),
            }
            match previous_id {
                Some(value) => std::env::set_var(env::DISCORD_CLIENT_ID, value),
                None => std::env::remove_var(env::DISCORD_CLIENT_ID),
            }
        }
    }
}
