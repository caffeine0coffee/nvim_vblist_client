use std::collections::HashMap;
use std::io::{BufReader, BufWriter, Read, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow};
use rmpv::Value;
use tokio::sync::{mpsc, oneshot};

/// A msgpack-rpc notification received from Neovim.
#[derive(Debug, Clone)]
pub struct RpcNotification {
    pub method: String,
    pub params: Vec<Value>,
}

type PendingMap = Arc<Mutex<HashMap<u32, oneshot::Sender<Result<Value>>>>>;

/// Asynchronous msgpack-rpc client communicating over Neovim's stdio pipes.
#[derive(Clone)]
pub struct RpcClient {
    next_msgid: Arc<AtomicU32>,
    write_tx: mpsc::UnboundedSender<Vec<u8>>,
    pending: PendingMap,
}

impl RpcClient {
    /// Spawns background reader and writer threads over the given streams and returns
    /// the RPC client along with a channel receiver for incoming notifications.
    pub fn spawn<R, W>(reader: R, writer: W) -> (Self, mpsc::UnboundedReceiver<RpcNotification>)
    where
        R: Read + Send + 'static,
        W: Write + Send + 'static,
    {
        let (write_tx, mut write_rx) = mpsc::unbounded_channel::<Vec<u8>>();
        let (notify_tx, notify_rx) = mpsc::unbounded_channel::<RpcNotification>();
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));

        // Writer thread: encodes are done on caller side; this thread flushes bytes to Neovim stdin.
        std::thread::Builder::new()
            .name("nvim-rpc-writer".into())
            .spawn(move || {
                let mut buf_writer = BufWriter::new(writer);
                while let Some(bytes) = write_rx.blocking_recv() {
                    if buf_writer.write_all(&bytes).is_err() {
                        break;
                    }
                    // Drain any queued messages before flushing for better batching.
                    while let Ok(more) = write_rx.try_recv() {
                        if buf_writer.write_all(&more).is_err() {
                            return;
                        }
                    }
                    if buf_writer.flush().is_err() {
                        break;
                    }
                }
            })
            .expect("failed to spawn nvim-rpc-writer thread");

        // Reader thread: decodes msgpack-rpc frames from Neovim stdout.
        let reader_pending = Arc::clone(&pending);
        let reader_write_tx = write_tx.clone();
        std::thread::Builder::new()
            .name("nvim-rpc-reader".into())
            .spawn(move || {
                let mut buf_reader = BufReader::new(reader);
                while let Ok(value) = rmpv::decode::read_value(&mut buf_reader) {
                    if !handle_incoming_frame(
                        value,
                        &reader_pending,
                        &notify_tx,
                        &reader_write_tx,
                    ) {
                        break;
                    }
                }
                // Fail all pending requests on disconnect.
                if let Ok(mut map) = reader_pending.lock() {
                    for (_, tx) in map.drain() {
                        let _ = tx.send(Err(anyhow!("Neovim RPC connection closed")));
                    }
                }
            })
            .expect("failed to spawn nvim-rpc-reader thread");

        let client = Self {
            next_msgid: Arc::new(AtomicU32::new(1)),
            write_tx,
            pending,
        };

        (client, notify_rx)
    }

    /// Sends an RPC request and awaits the response from Neovim.
    pub async fn request(&self, method: &str, params: Vec<Value>) -> Result<Value> {
        let msgid = self.next_msgid.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();

        {
            let mut map = self
                .pending
                .lock()
                .map_err(|_| anyhow!("RPC pending map poisoned"))?;
            map.insert(msgid, tx);
        }

        let frame = Value::Array(vec![
            Value::from(0u64),
            Value::from(msgid as u64),
            Value::from(method),
            Value::Array(params),
        ]);

        let mut buf = Vec::with_capacity(64);
        rmpv::encode::write_value(&mut buf, &frame)
            .context("failed to encode msgpack-rpc request")?;

        if self.write_tx.send(buf).is_err() {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&msgid);
            }
            return Err(anyhow!("Neovim RPC writer channel closed"));
        }

        rx.await
            .map_err(|_| anyhow!("Neovim RPC response channel dropped"))?
    }

    /// Sends a fire-and-forget RPC notification to Neovim.
    pub fn notify(&self, method: &str, params: Vec<Value>) -> Result<()> {
        let frame = Value::Array(vec![
            Value::from(2u64),
            Value::from(method),
            Value::Array(params),
        ]);

        let mut buf = Vec::with_capacity(64);
        rmpv::encode::write_value(&mut buf, &frame)
            .context("failed to encode msgpack-rpc notification")?;

        self.write_tx
            .send(buf)
            .map_err(|_| anyhow!("Neovim RPC writer channel closed"))
    }
}

fn handle_incoming_frame(
    value: Value,
    pending: &PendingMap,
    notify_tx: &mpsc::UnboundedSender<RpcNotification>,
    write_tx: &mpsc::UnboundedSender<Vec<u8>>,
) -> bool {
    let Value::Array(mut items) = value else {
        return true;
    };
    if items.is_empty() {
        return true;
    }

    let msg_type = items[0].as_u64();
    match msg_type {
        // Request: [0, msgid, method, params]
        Some(0) if items.len() >= 4 => {
            let msgid = items[1].as_u64().unwrap_or(0);
            let response = Value::Array(vec![
                Value::from(1u64),
                Value::from(msgid),
                Value::from("client does not handle RPC requests"),
                Value::Nil,
            ]);
            let mut buf = Vec::new();
            if rmpv::encode::write_value(&mut buf, &response).is_ok() {
                let _ = write_tx.send(buf);
            }
            true
        }
        // Response: [1, msgid, error, result]
        Some(1) if items.len() >= 4 => {
            let msgid = items[1].as_u64().unwrap_or(0) as u32;
            let result = items.pop().unwrap_or(Value::Nil);
            let error = items.pop().unwrap_or(Value::Nil);

            let sender = pending.lock().ok().and_then(|mut map| map.remove(&msgid));
            if let Some(tx) = sender {
                if error.is_nil() {
                    let _ = tx.send(Ok(result));
                } else {
                    let _ = tx.send(Err(anyhow!("Neovim RPC error: {}", error)));
                }
            }
            true
        }
        // Notification: [2, method, params]
        Some(2) if items.len() >= 3 => {
            let params_val = items.pop().unwrap_or(Value::Nil);
            let method_val = items.pop().unwrap_or(Value::Nil);
            let method = method_val.as_str().unwrap_or_default().to_string();
            let params = match params_val {
                Value::Array(arr) => arr,
                other => vec![other],
            };
            notify_tx.send(RpcNotification { method, params }).is_ok()
        }
        _ => true,
    }
}
