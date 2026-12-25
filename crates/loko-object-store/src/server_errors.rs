//! What the adapter does if a store carries a request out and then answers with a server error. The store is an HTTP
//! server on this machine, as much of S3, GCS, Azure, and HTTP as the requests here need.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use loko_store::{Error, Store};

use super::ObjectStoreAdapter;

/// What the server has, and what it was asked.
#[derive(Default)]
struct State {
    objects: HashSet<String>,
    /// The methods of the requests.
    requests: Vec<String>,
    /// Whether the next request gets 503 once it is carried out.
    fails: bool,
}

#[derive(Clone, Default)]
struct Server(Arc<Mutex<State>>);

impl Server {
    /// Starts it, and returns its address. It ends with the test's process.
    fn start(&self) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let server = self.clone();
        std::thread::spawn(move || {
            for connection in listener.incoming() {
                let server = server.clone();
                std::thread::spawn(move || server.serve(&connection.unwrap()));
            }
        });
        address
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Carries the next request out, answers it with 503, and forgets the requests before.
    fn fail_next(&self) {
        let mut state = self.state();
        (state.fails, state.requests) = (true, vec![]);
    }

    /// Answers requests until the client closes the connection.
    fn serve(&self, mut connection: &TcpStream) {
        let mut reader = BufReader::new(connection);
        loop {
            let mut lines = vec![];
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                match line.trim_end() {
                    "" => break,
                    line => lines.push(line.to_ascii_lowercase()),
                }
            }
            let length = lines.iter().find_map(|line| line.strip_prefix("content-length:")?.trim().parse().ok());
            reader.read_exact(&mut vec![0; length.unwrap_or(0)]).unwrap();
            let if_absent = ["if-none-match: *", "x-goog-if-generation-match: 0"];
            let if_absent = lines.iter().any(|line| if_absent.contains(&line.as_str()));
            let (method, rest) = lines[0].split_once(' ').unwrap();
            let status = self.answer(method, rest.split(' ').next().unwrap(), if_absent);
            write!(connection, "HTTP/1.1 {status}\r\nETag: \"1\"\r\nContent-Length: 0\r\n\r\n").unwrap();
        }
    }

    fn answer(&self, method: &str, path: &str, if_absent: bool) -> &'static str {
        let mut state = self.state();
        state.requests.push(method.to_string());
        let there = state.objects.contains(path);
        let status = match method {
            "put" if there && if_absent => "412 Precondition Failed",
            "put" => {
                state.objects.insert(path.to_string());
                "201 Created"
            }
            "delete" if !state.objects.remove(path) => "404 Not Found",
            "delete" => "204 No Content",
            // A delete of several objects.
            _ => "200 OK",
        };
        if std::mem::take(&mut state.fails) { "503 Slow Down" } else { status }
    }
}

/// An adapter for a store of each kind, and its server.
fn stores() -> Vec<(ObjectStoreAdapter, Server, &'static str)> {
    let store = |root: &str, options: &[(&str, &str)]| {
        let server = Server::default();
        let address = server.start();
        let filled = |text: &str| text.replace("ADDRESS", &address);
        let options = options.iter().map(|(key, value)| (*key, filled(value)));
        let options = options.chain([("allow_http", "true".to_string()), ("skip_signature", "true".to_string())]);
        (ObjectStoreAdapter::from_url(&filled(root), options).unwrap(), server)
    };
    let s3 = [("aws_endpoint", "http://ADDRESS"), ("aws_disable_bulk_delete", "true")];
    let (s3, s3_server) = store("s3://bucket", &s3);
    // This client wants a token for each write, signature or not, and would ask Google's own address for one.
    let gcs = [("google_base_url", "http://ADDRESS"), ("google_bearer_token", "token")];
    let (gcs, gcs_server) = store("gs://bucket", &gcs);
    let azure = [("azure_endpoint", "http://ADDRESS"), ("azure_storage_account_name", "account")];
    let (azure, azure_server) = store("az://container", &azure);
    let (http, http_server) = store("http://ADDRESS", &[]);
    vec![
        (s3, s3_server, "s3://bucket/a"),
        (gcs, gcs_server, "gs://bucket/a"),
        (azure, azure_server, "az://container/a"),
        (http, http_server, "http"),
    ]
}

/// If it were sent again, the caller's own object would refuse it, and it would read as another writer's.
#[tokio::test]
async fn a_put_if_absent_is_sent_once() {
    for (store, server, uri) in stores() {
        if uri == "http" {
            let uri = format!("{}a", store.root);
            assert!(matches!(store.put_if_absent(&uri, vec![]).await, Err(Error::Unsupported(_))));
            assert_eq!(server.state().requests, [""; 0]);
            continue;
        }
        server.fail_next();
        let answer = store.put_if_absent(uri, b"1".to_vec()).await;
        assert!(matches!(answer, Err(Error::Store(_))), "{uri}: {answer:?}");
        assert_eq!(server.state().requests, ["put"], "{uri}");
        assert!(!store.put_if_absent(uri, b"2".to_vec()).await.unwrap(), "{uri}: it was carried out");
        assert!(store.put_if_absent(&format!("{uri}2"), b"1".to_vec()).await.unwrap(), "{uri}");
    }
}

/// If it were sent again, it could take what another writer has put there since.
#[tokio::test]
async fn a_delete_is_sent_once() {
    for (store, server, uri) in stores() {
        let uri = if uri == "http" { format!("{}a", store.root) } else { uri.to_string() };
        store.put(&uri, b"1".to_vec()).await.unwrap();
        server.fail_next();
        let answer = store.delete(std::slice::from_ref(&uri)).await;
        assert!(matches!(answer, Err(Error::Store(_))), "{uri}: {answer:?}");
        assert_eq!(server.state().requests.len(), 1, "{uri}");
    }
}

/// Everything else is, as before.
#[tokio::test]
async fn other_requests_are_sent_again() {
    for (store, server, uri) in stores() {
        let uri = if uri == "http" { format!("{}a", store.root) } else { uri.to_string() };
        server.fail_next();
        store.put(&uri, b"1".to_vec()).await.unwrap();
        assert_eq!(server.state().requests, ["put", "put"], "{uri}");
    }
}
