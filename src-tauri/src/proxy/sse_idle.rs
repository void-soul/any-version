//! SSE 内容空闲看门狗：**只有 `data:` 帧续命**（对齐参考 423d697）。
//!
//! 我们原先只有「总超时」（代理 600s / 聚合 `idle_timeout_secs`），以及聚合层
//! 「两个 chunk 之间没字节就终止」的空闲超时 —— 后者**任何字节**都续命，
//! 于是上游只发心跳（`: ping` / 空行 / 只有 `event:` 没有 data 的帧）就能把一条
//! 死流无限续下去，总超时形同虚设。
//!
//! 参考侧的口径是「内容空闲」：任何 `data:` 帧续命，纯保活不算 —— 这样既不会误杀
//! 长时间思考/工具调用流（它们会持续吐 data 帧），也不会被心跳骗过去。
//!
//! 抽成独立模块的原因：代理（`proxy/server/response.rs` 三条流式路径）与聚合
//! （`commands/ai/aggregate`）都要用同一份判据，两处各写一份必然漂移。

use std::time::Duration;

use bytes::Bytes;

/// 两个「内容帧」之间的最大间隔（参考 `IdleTimeoutSeconds` 默认 300s）。
///
/// 与总超时是两层：总超时管「整条流最多多久」，这里管「多久没有新内容」。
pub const CONTENT_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

/// 一个字节块里是否含 `data:` 帧。
///
/// 按**子串**而不是「整行前缀」判：chunk 边界可能把一行切成两半，按行前缀会漏判
/// 从而误杀正常流；心跳帧里出现 `data:` 字面量的概率可以忽略。
pub fn has_data_frame(bytes: &[u8]) -> bool {
    bytes.windows(5).any(|window| window == b"data:")
}

/// 给上游字节流套上内容空闲看门狗。
///
/// 超时以 `io::Error(TimedOut)` 收尾：axum 会把它当连接错误传给客户端，客户端至少
/// 能立刻报错而不是无限挂住。纯保活帧照常透传，只是不续命。
///
/// 错误类型泛型化：调用方既有 `reqwest::Error`（代理/聚合的 `bytes_stream()`），
/// 也有测试里的自定义错误，统一转成 `io::Error` 往外抛。
pub fn content_idle_stream<S, E>(
    inner: S,
    idle: Duration,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>>
where
    S: futures_util::Stream<Item = Result<Bytes, E>> + Send + 'static,
    E: std::fmt::Display + Send + 'static,
{
    async_stream::stream! {
        // Pin 到堆上：reqwest 的 `bytes_stream()` 只承诺 `impl Stream`，不承诺 Unpin，
        // 而 `StreamExt::next` 需要 Unpin。`Pin<Box<S>>` 本身是 Unpin。
        let mut inner = Box::pin(inner);
        let mut last_content = std::time::Instant::now();
        loop {
            let remaining = idle
                .checked_sub(last_content.elapsed())
                .unwrap_or(Duration::ZERO);
            if remaining.is_zero() {
                yield Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!("上游流式响应内容空闲超时（{}s 无 data 帧）", idle.as_secs()),
                ));
                break;
            }
            match tokio::time::timeout(remaining, futures_util::StreamExt::next(&mut inner)).await {
                Ok(Some(Ok(chunk))) => {
                    if has_data_frame(&chunk) {
                        last_content = std::time::Instant::now();
                    }
                    yield Ok(chunk);
                }
                Ok(Some(Err(e))) => {
                    yield Err(std::io::Error::new(std::io::ErrorKind::Other, e.to_string()));
                    break;
                }
                Ok(None) => break,
                Err(_) => {
                    yield Err(std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        format!("上游流式响应内容空闲超时（{}s 无 data 帧）", idle.as_secs()),
                    ));
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt;

    #[test]
    fn data_frames_are_content_and_keepalives_are_not() {
        assert!(has_data_frame(b"data: {\"a\":1}\n\n"));
        assert!(has_data_frame(b"event: message\ndata: {}\n\n"));
        // 空 data 帧也算 data 帧（参考口径：任何 data: 帧续命）
        assert!(has_data_frame(b"data: \n\n"));
        // 纯保活：注释行 / 空行 / 只有 event 的帧都不算
        assert!(!has_data_frame(b": ping\n\n"));
        assert!(!has_data_frame(b"\n\n"));
        assert!(!has_data_frame(b"event: ping\n\n"));
        assert!(!has_data_frame(b""));
    }

    #[tokio::test]
    async fn keepalive_only_stream_times_out_even_though_bytes_keep_arriving() {
        // 每 10ms 吐一次保活帧，但内容空闲窗口只有 80ms → 必须超时
        let inner = async_stream::stream! {
            for _ in 0..100 {
                tokio::time::sleep(Duration::from_millis(10)).await;
                yield Ok::<Bytes, String>(Bytes::from_static(b": ping\n\n"));
            }
        };
        let mut guarded = Box::pin(content_idle_stream(inner, Duration::from_millis(80)));
        let mut saw_timeout = false;
        while let Some(item) = guarded.next().await {
            if let Err(e) = item {
                assert_eq!(e.kind(), std::io::ErrorKind::TimedOut, "{e}");
                assert!(e.to_string().contains("内容空闲超时"), "{e}");
                saw_timeout = true;
                break;
            }
        }
        assert!(saw_timeout, "只有保活帧的流必须被判内容空闲超时");
    }

    #[tokio::test]
    async fn data_frames_keep_the_stream_alive() {
        // 每 10ms 吐一次 data 帧，窗口 80ms：跑满 20 帧也不该超时
        let inner = async_stream::stream! {
            for i in 0..20 {
                tokio::time::sleep(Duration::from_millis(10)).await;
                yield Ok::<Bytes, String>(Bytes::from(format!("data: {i}\n\n")));
            }
        };
        let mut guarded = Box::pin(content_idle_stream(inner, Duration::from_millis(80)));
        let mut frames = 0;
        while let Some(item) = guarded.next().await {
            item.expect("data 帧续命的流不该报错");
            frames += 1;
        }
        assert_eq!(frames, 20);
    }

    #[tokio::test]
    async fn upstream_error_and_eof_pass_through() {
        let inner = async_stream::stream! {
            yield Ok::<Bytes, String>(Bytes::from_static(b"data: 1\n\n"));
            yield Err("boom".to_string());
        };
        let mut guarded = Box::pin(content_idle_stream(inner, Duration::from_secs(5)));
        assert!(guarded.next().await.unwrap().is_ok());
        let err = guarded.next().await.unwrap().unwrap_err();
        assert!(err.to_string().contains("boom"), "{err}");
        assert!(guarded.next().await.is_none());
    }
}
