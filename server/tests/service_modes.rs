//! Exercise the actual executable in isolated working directories.
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Server {
    process: Child,
    root: PathBuf,
    port: u16,
}

/// Fresh SQLite database path for an isolated test server. The server
/// creates the file and applies its own migrations at startup.
fn empty_database(root: &std::path::Path) -> String {
    root.join("kingsraid.db").to_string_lossy().into_owned()
}

impl Server {
    fn start(mode: &str) -> Self {
        Self::start_with_env(mode, &[])
    }

    fn start_with_env(mode: &str, extra_env: &[(&str, &str)]) -> Self {
        let root =
            std::env::temp_dir().join(format!("sprk-service-modes-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("client-updates/stable")).unwrap();
        std::fs::write(
            root.join("client-updates/stable/manifest.json"),
            br#"{"version":"test"}"#,
        )
        .unwrap();
        // Bind ephemeral chat/battle ports in game mode. Invalid addresses and
        // no database ensure updates mode truly bypasses game startup.
        let database = (mode != "updates").then(|| empty_database(&root));
        let reservation = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reservation.local_addr().unwrap().port();
        drop(reservation);
        let log = std::fs::File::create(root.join("server.log")).unwrap();
        let process = Command::new(env!("CARGO_BIN_EXE_sprk-server"))
            .current_dir(&root)
            .env_remove("SPRK_SERVICE_MODE")
            .env_remove("DATABASE_URL")
            .env_remove("DATABASE_MIGRATION_URL")
            .envs(database.map(|url| ("DATABASE_URL", url)))
            .envs((mode != "default").then_some(("SPRK_SERVICE_MODE", mode)))
            .env_remove("SPRK_OFFLINE_MODE")
            .envs(extra_env.iter().copied())
            .env("SPRK_UPDATES_DIR", root.join("client-updates"))
            .env("PORT", port.to_string())
            .env("SERVER_HOST", "play.example.test")
            .env("SERVER_HTTPS", "true")
            .env_remove("LOGIN_SERVER")
            .env_remove("SPRK_WEBSOCKET_ORIGIN")
            .env("GAME_TABLES_PATH", root.join("missing-tables"))
            .env(
                "CHAT_BIND",
                if mode == "updates" {
                    "invalid address"
                } else {
                    "127.0.0.1"
                },
            )
            .env("CHAT_PORT", "0")
            .env(
                "BATTLE_BIND",
                if mode == "updates" {
                    "invalid address"
                } else {
                    "127.0.0.1"
                },
            )
            .env("BATTLE_PORT", "0")
            .env_remove("BATTLE_WORKER_EXECUTABLE")
            .env_remove("BATTLE_SERVICE_KEY")
            .stdout(Stdio::from(log.try_clone().unwrap()))
            .stderr(Stdio::from(log))
            .spawn()
            .unwrap();
        let mut server = Self {
            process,
            root,
            port,
        };
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
            if let Some(status) = server.process.try_wait().unwrap() {
                panic!(
                    "{mode} startup exited {status}: {}",
                    std::fs::read_to_string(server.root.join("server.log")).unwrap()
                );
            }
            assert!(Instant::now() < deadline, "{mode} startup timed out");
            std::thread::sleep(Duration::from_millis(50));
        }
        server
    }

    fn get(&self, path: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    fn upgrade(&self, path: &str) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n").unwrap();
        let mut headers = vec![];
        while !headers.ends_with(b"\r\n\r\n") {
            let mut byte = [0]; stream.read_exact(&mut byte).unwrap(); headers.push(byte[0]);
            assert!(headers.len() < 8192);
        }
        assert!(String::from_utf8(headers).unwrap().starts_with("HTTP/1.1 101"));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn updates_mode_runs_without_a_database_tables_or_game_transports() {
    let server = Server::start("updates");
    assert!(server.get("/health").starts_with("HTTP/1.1 200"));
    assert!(server
        .get("/updates/stable/manifest.json")
        .contains("{\"version\":\"test\"}"));
    assert!(server.get("/host.json").starts_with("HTTP/1.1 404"));
    assert!(server.get("/ws/chat").starts_with("HTTP/1.1 404"));
    assert!(server.get("/ws/battle").starts_with("HTTP/1.1 404"));
    let log = std::fs::read_to_string(server.root.join("server.log")).unwrap();
    assert!(!log.contains("Database initialized"));
    assert!(!log.contains("Message server listening"));
    assert!(!log.contains("Conquest battle server listening"));
}

#[test]
fn game_and_all_modes_expose_the_expected_endpoints() {
    for mode in ["default", "game", "all"] {
        let server = Server::start_with_env(mode, &[("SPRK_OFFLINE_MODE", "0")]);
        assert!(server.get("/health").starts_with("HTTP/1.1 200"));
        assert!(server.get("/host.json").starts_with("HTTP/1.1 200"));
        assert!(server.get("/host.json").contains("https://play.example.test/cdn/"));
        // Parameterised routes (path syntax changed in axum 0.8).
        assert!(server.get("/cdn/1.2.3/patch.json").contains(r#"{"Archives":[]}"#));
        assert!(server.get("/sprk/live/1/host_1.0_304dbdffe094.json").contains("https://play.example.test/cdn/"));
        server.upgrade("/ws/chat");
        server.upgrade("/ws/battle");
        let log = std::fs::read_to_string(server.root.join("server.log")).unwrap();
        assert!(log.contains("Database initialized"), "{mode}: {log}");
        let expected = if mode == "all" {
            "HTTP/1.1 200"
        } else {
            "HTTP/1.1 404"
        };
        assert!(
            server
                .get("/updates/stable/manifest.json")
                .starts_with(expected),
            "{mode}"
        );
    }
}

#[test]
fn offline_mode_defaults_on_and_disables_coop_battle_ws() {
    let server = Server::start("game");
    assert!(server.get("/health").starts_with("HTTP/1.1 200"));
    assert!(server.get("/host.json").starts_with("HTTP/1.1 200"));
    let log = std::fs::read_to_string(server.root.join("server.log")).unwrap();
    assert!(log.contains("Database initialized"), "{log}");
    assert!(log.contains("Offline mode: TCP chat server disabled"), "{log}");
    assert!(!log.contains("Message server listening"), "{log}");
}
