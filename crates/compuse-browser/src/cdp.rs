use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CdpError {
    Socket(String),
    Protocol { code: i64, message: String },
    Closed,
}

impl std::fmt::Display for CdpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Socket(detail) => write!(formatter, "socket error: {detail}"),
            Self::Protocol { code, message } => {
                write!(formatter, "protocol error {code}: {message}")
            }
            Self::Closed => formatter.write_str("the DevTools connection closed"),
        }
    }
}

impl std::error::Error for CdpError {}

pub struct Connection {
    socket: WebSocket<TcpStream>,
    next_id: u64,
}

impl Connection {
    pub fn open(url: &str, timeout: Duration) -> Result<Self, CdpError> {
        let authority = url
            .strip_prefix("ws://")
            .and_then(|rest| rest.split('/').next())
            .ok_or_else(|| {
                CdpError::Socket("only ws:// DevTools endpoints are supported".to_owned())
            })?;
        let address = authority
            .to_socket_addrs()
            .map_err(|error| CdpError::Socket(error.to_string()))?
            .next()
            .ok_or_else(|| CdpError::Socket("endpoint did not resolve".to_owned()))?;
        let stream = TcpStream::connect_timeout(&address, timeout)
            .map_err(|error| CdpError::Socket(error.to_string()))?;
        stream
            .set_read_timeout(Some(timeout))
            .map_err(|error| CdpError::Socket(error.to_string()))?;
        stream
            .set_write_timeout(Some(timeout))
            .map_err(|error| CdpError::Socket(error.to_string()))?;
        stream
            .set_nodelay(true)
            .map_err(|error| CdpError::Socket(error.to_string()))?;
        let (socket, _) = tungstenite::client(url, stream)
            .map_err(|error| CdpError::Socket(error.to_string()))?;
        Ok(Self { socket, next_id: 0 })
    }

    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, CdpError> {
        self.next_id += 1;
        let id = self.next_id;
        let message = json!({"id": id, "method": method, "params": params}).to_string();
        self.socket
            .send(Message::text(message))
            .map_err(|error| CdpError::Socket(error.to_string()))?;
        loop {
            let text = match self
                .socket
                .read()
                .map_err(|error| CdpError::Socket(error.to_string()))?
            {
                Message::Text(text) => text,
                Message::Close(_) => return Err(CdpError::Closed),
                _ => continue,
            };
            let Ok(reply) = serde_json::from_str::<Value>(text.as_str()) else {
                continue;
            };
            if reply["id"].as_u64() != Some(id) {
                continue;
            }
            if let Some(error) = reply.get("error") {
                return Err(CdpError::Protocol {
                    code: error["code"].as_i64().unwrap_or(0),
                    message: error["message"].as_str().unwrap_or("").to_owned(),
                });
            }
            return Ok(reply["result"].clone());
        }
    }
}
