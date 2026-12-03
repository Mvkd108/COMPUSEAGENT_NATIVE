use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

pub type Headers = Vec<(&'static str, &'static str)>;

pub struct Reply {
    pub status: u16,
    pub headers: Headers,
    pub body: String,
}

pub fn reply(status: u16, headers: Headers, body: impl Into<String>) -> Reply {
    Reply {
        status,
        headers,
        body: body.into(),
    }
}

pub struct Recorded {
    pub head: String,
    pub body: String,
}

pub struct MockServer {
    pub url: String,
    requests: Arc<Mutex<Vec<Recorded>>>,
    worker: Option<JoinHandle<()>>,
}

impl MockServer {
    pub fn start(responses: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        let worker = std::thread::spawn(move || {
            for Reply {
                status,
                headers,
                body,
            } in responses
            {
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    head.push_str(&line);
                }
                let length = head
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|value| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                let mut request_body = vec![0; length];
                reader.read_exact(&mut request_body).unwrap();
                log.lock().unwrap().push(Recorded {
                    head,
                    body: String::from_utf8(request_body).unwrap(),
                });
                if status == 0 {
                    std::thread::sleep(Duration::from_millis(800));
                    continue;
                }
                let mut writer = stream;
                let extra: String = headers
                    .iter()
                    .map(|(name, value)| format!("{name}: {value}\r\n"))
                    .collect();
                let response = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n{extra}\r\n{body}",
                    body.len()
                );
                writer.write_all(response.as_bytes()).unwrap();
            }
        });
        Self {
            url,
            requests,
            worker: Some(worker),
        }
    }

    pub fn finish(mut self) -> Vec<Recorded> {
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
        std::mem::take(&mut *self.requests.lock().unwrap())
    }
}

pub fn header<'a>(recorded: &'a Recorded, name: &str) -> Option<&'a str> {
    recorded.head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}
