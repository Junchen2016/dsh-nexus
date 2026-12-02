//! 极简 CDP（Chrome DevTools Protocol）客户端。
//!
//! 只做三件事：
//!   1. 用 `tungstenite` 连上 `ws://127.0.0.1:<port>/devtools/browser/<uuid>`
//!   2. 发命令 / 收响应（按 id 配对）
//!   3. 收事件（按 method 分发）
//!
//! 为什么不用 `chromiumoxide`：那套要 tokio + async trait + 一大堆 feature，
//! 而我们实际只需要十几条命令，自己写反而更小更好调。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

type Sock = WebSocket<MaybeTlsStream<std::net::TcpStream>>;

/// 一条命令的应答。
pub struct Reply {
    pub result: Value,
    pub error: Option<String>,
}

pub struct Cdp {
    sock: Mutex<Sock>,
    next_id: AtomicU64,
    /// 事件订阅：method → 回调。回调在接收循环里同步执行，别做重活。
    handlers: Mutex<HashMap<String, Vec<Box<dyn Fn(&Value) + Send + Sync>>>>,
}

impl Cdp {
    /// 连上并切到非阻塞读（用超时轮询代替 select）。
    pub fn connect(ws_url: &str) -> Result<Arc<Self>, String> {
        // tungstenite 0.27 的 connect 自己解析 URL、自建 TcpStream，
        // 返回 MaybeTlsStream 包装。我们连的是 ws://，永远是 Plain。
        let (sock, _resp) =
            tungstenite::connect(ws_url).map_err(|e| format!("WebSocket 握手失败：{e}"))?;

        // 读超时用 250ms 轮询代替 select —— 我们只有一个连接，
        // 每条命令都在等自己的 id，超时跳出去看一眼 deadline 就够。
        if let MaybeTlsStream::Plain(s) = sock.get_ref() {
            let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
            let _ = s.set_nodelay(true);
        }

        Ok(Arc::new(Self {
            sock: Mutex::new(sock),
            next_id: AtomicU64::new(1),
            handlers: Mutex::new(HashMap::new()),
        }))
    }

    /// 发一条命令并同步等它的应答。
    pub fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        self.call_session(method, params, None)
    }

    /// 同上，但带 sessionId —— 附着到某个 target 之后必须走这条，
    /// 否则命令会落到 browser 级（`Page.evaluate` 这类在 browser 级不存在）。
    pub fn call_session(
        &self,
        method: &str,
        params: Value,
        session: Option<&str>,
    ) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let mut payload = json!({ "id": id, "method": method, "params": params });
        if let Some(s) = session {
            payload["sessionId"] = json!(s);
        }

        {
            let mut sock = self.sock.lock().unwrap();
            sock.send(Message::Text(payload.to_string().into()))
                .map_err(|e| format!("发送 {method} 失败：{e}"))?;
        }

        // 边收边派事件，直到等到自己的 id
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            if std::time::Instant::now() >= deadline {
                return Err(format!("{method} 超时"));
            }
            match self.pump_once() {
                PumpResult::Got(v) => {
                    if v.get("id").and_then(|x| x.as_u64()) == Some(id) {
                        return match v.get("error") {
                            Some(e) if !e.is_null() => Err(format!(
                                "{method} 失败：{}",
                                e.get("message").and_then(|m| m.as_str()).unwrap_or("unknown")
                            )),
                            _ => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
                        };
                    }
                    // 别人的响应（比如嵌套 session）直接丢
                }
                PumpResult::Nothing => {}
                PumpResult::Closed => return Err(format!("{method} 时连接已关闭")),
            }
        }
    }

    /// 注册事件处理器。
    pub fn on(&self, method: &str, f: impl Fn(&Value) + Send + Sync + 'static) {
        let mut h = self.handlers.lock().unwrap();
        h.entry(method.to_string())
            .or_default()
            .push(Box::new(f));
    }

    /// 阻塞循环：持续收事件。跑在独立线程里。
    pub fn run_forever(self: Arc<Self>) {
        loop {
            match self.pump_once() {
                PumpResult::Closed => break,
                _ => {}
            }
        }
    }

    fn pump_once(&self) -> PumpResult {
        let msg = {
            let mut sock = self.sock.lock().unwrap();
            match sock.read() {
                Ok(m) => m,
                Err(tungstenite::Error::Io(e))
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return PumpResult::Nothing
                }
                Err(tungstenite::Error::ConnectionClosed) | Err(tungstenite::Error::AlreadyClosed) => {
                    return PumpResult::Closed
                }
                Err(_) => return PumpResult::Nothing,
            }
        };

        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Binary(b) => match String::from_utf8(b.to_vec()) {
                Ok(s) => s,
                Err(_) => return PumpResult::Nothing,
            },
            Message::Close(_) => return PumpResult::Closed,
            _ => return PumpResult::Nothing,
        };

        let v: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => return PumpResult::Nothing,
        };

        // 事件：{"method": "...", "params": {...}}，没有 id
        if v.get("id").is_none() {
            if let Some(m) = v.get("method").and_then(|x| x.as_str()).and_then(|s| Some(s.to_string())) {
                let params = v.get("params").cloned().unwrap_or(Value::Null);
                let handlers = self.handlers.lock().unwrap();
                if let Some(list) = handlers.get(&m) {
                    for f in list {
                        f(&params);
                    }
                }
            }
            return PumpResult::Nothing;
        }

        PumpResult::Got(v)
    }
}

enum PumpResult {
    Got(Value),
    Nothing,
    Closed,
}

/// 在 browser 级连接上开一个页面级 session。
///
/// CDP 的两种用法：
///   - `Target.attachToTarget { flatten: true }` 拿到 sessionId，
///     之后每条命令都带 `sessionId` 字段
///   - 直接连页面的 `webSocketDebuggerUrl`
///
/// 我们走第一种：一个连接管全部，省心。
pub fn attach_page(cdp: &Cdp, target_url_contains: &str) -> Result<String, String> {
    let list = cdp.call("Target.getTargets", json!({}))?;
    let targets = list
        .get("targetInfos")
        .and_then(|x| x.as_array())
        .ok_or_else(|| "Target.getTargets 返回格式异常".to_string())?;

    let target = targets
        .iter()
        .find(|t| {
            t.get("type").and_then(|x| x.as_str()) == Some("page")
                && t.get("url")
                    .and_then(|x| x.as_str())
                    .map(|u| u.contains(target_url_contains))
                    .unwrap_or(false)
        })
        .or_else(|| {
            targets
                .iter()
                .find(|t| t.get("type").and_then(|x| x.as_str()) == Some("page"))
        })
        .ok_or_else(|| "找不到任何 page target".to_string())?;

    let target_id = target
        .get("targetId")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "targetId 缺失".to_string())?;

    let r = cdp.call(
        "Target.attachToTarget",
        json!({ "targetId": target_id, "flatten": true }),
    )?;

    r.get("sessionId")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "attachToTarget 没给 sessionId".to_string())
}
