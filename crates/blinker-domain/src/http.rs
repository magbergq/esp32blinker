//! Zero-allocation `#![no_std]` HTTP/1.1 request parser and response builder.
//!
//! Parses incoming HTTP requests from a raw byte slice (`&[u8]`), updates the
//! [`BlinkScheduler`] state machine, and formats HTTP responses directly into a
//! caller-provided `&mut [u8]` buffer without heap allocations or panicking indexing.

use core::fmt::{self, Write};

use crate::mode::BlinkMode;
use crate::scheduler::BlinkScheduler;
use crate::web_ui::render_dashboard;

/// Errors produced while parsing an HTTP request or formatting a response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpError {
    /// Request line is missing or not valid ASCII/UTF-8.
    MalformedRequest,
    /// HTTP method is neither `GET` nor `POST`.
    UnsupportedMethod,
    /// Query string did not specify a valid [`BlinkMode`].
    InvalidMode,
    /// Caller-supplied `response_buf` is too small to hold the formatted HTTP response.
    BufferTooSmall,
}

/// Safe fixed-buffer byte writer implementing [`core::fmt::Write`].
#[derive(Debug)]
pub struct SliceWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> SliceWriter<'a> {
    /// Wraps a mutable byte slice for zero-allocation formatting.
    #[must_use]
    pub fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    /// Returns the number of bytes written so far.
    #[must_use]
    pub const fn written(&self) -> usize {
        self.pos
    }
}

impl Write for SliceWriter<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        let end = self.pos.checked_add(bytes.len()).ok_or(fmt::Error)?;
        let dest = self.buf.get_mut(self.pos..end).ok_or(fmt::Error)?;
        dest.copy_from_slice(bytes);
        self.pos = end;
        Ok(())
    }
}

/// Parses an HTTP/1.1 request in `raw_request`, applies any mode transition to
/// `scheduler`, and writes the complete HTTP response into `response_buf`.
///
/// Returns the number of response bytes written into `response_buf`.
///
/// # Errors
///
/// Returns [`HttpError`] if the request is malformed, uses an unsupported HTTP method,
/// requests an invalid blink mode on `/set`, or exceeds `response_buf`.
pub fn handle_http_request(
    raw_request: &[u8],
    scheduler: &mut BlinkScheduler,
    response_buf: &mut [u8],
) -> Result<usize, HttpError> {
    let request_str = core::str::from_utf8(raw_request).map_err(|_| HttpError::MalformedRequest)?;
    let first_line = request_str
        .lines()
        .next()
        .ok_or(HttpError::MalformedRequest)?;

    let mut parts = first_line.split_whitespace();
    let method = parts.next().ok_or(HttpError::MalformedRequest)?;
    let target = parts.next().ok_or(HttpError::MalformedRequest)?;

    if method != "GET" && method != "POST" {
        return Err(HttpError::UnsupportedMethod);
    }

    let (path, query) = split_path_and_query(target);

    if path == "/" || path == "/index.html" {
        return render_dashboard(scheduler, response_buf);
    }

    if path == "/api/state" {
        return write_json_state(scheduler, response_buf);
    }

    if path == "/set" {
        let effective_query = if query.is_empty() && method == "POST" {
            extract_http_body(request_str)
        } else {
            query
        };
        let (next_mode, is_ajax) = parse_set_query(effective_query)?;
        scheduler.set_mode(next_mode);

        if is_ajax {
            return write_json_state(scheduler, response_buf);
        }
        return write_redirect_root(response_buf);
    }

    write_not_found(response_buf)
}

fn split_path_and_query(target: &str) -> (&str, &str) {
    let Some((path, query)) = target.split_once('?') else {
        return (target, "");
    };
    (path, query)
}

fn extract_http_body(request_str: &str) -> &str {
    if let Some((_, body)) = request_str.split_once("\r\n\r\n") {
        return body.trim();
    }
    if let Some((_, body)) = request_str.split_once("\n\n") {
        return body.trim();
    }
    ""
}

fn parse_set_query(query: &str) -> Result<(BlinkMode, bool), HttpError> {
    let mut mode_slug: Option<&str> = None;
    let mut on_ms: Option<u32> = None;
    let mut off_ms: Option<u32> = None;
    let mut is_ajax = false;

    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, val) = pair.split_once('=').unwrap_or((pair, ""));
        if key == "mode" {
            mode_slug = Some(val);
        } else if key == "on_ms" {
            on_ms = val.parse::<u32>().ok();
        } else if key == "off_ms" {
            off_ms = val.parse::<u32>().ok();
        } else if key == "ajax" {
            is_ajax = val == "1" || val.eq_ignore_ascii_case("true");
        }
    }

    let slug = mode_slug.ok_or(HttpError::InvalidMode)?;
    let mode = BlinkMode::from_slug(slug, on_ms, off_ms).ok_or(HttpError::InvalidMode)?;
    Ok((mode, is_ajax))
}

fn write_json_state(
    scheduler: &BlinkScheduler,
    response_buf: &mut [u8],
) -> Result<usize, HttpError> {
    let mode = scheduler.mode();
    let (on_dur, off_dur) = scheduler.current_phase_durations();
    let mut w = SliceWriter::new(response_buf);
    write!(
        w,
        "HTTP/1.1 200 OK\r\n\
         Content-Type: application/json\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n\
         {{\"mode\":\"{}\",\"label\":\"{}\",\"led\":\"{}\",\"on_ms\":{},\"off_ms\":{}}}",
        mode.name(),
        mode.label(),
        scheduler.led_state().as_str(),
        on_dur.as_u32(),
        off_dur.as_u32()
    )
    .map_err(|_| HttpError::BufferTooSmall)?;

    Ok(w.written())
}

fn write_redirect_root(response_buf: &mut [u8]) -> Result<usize, HttpError> {
    let mut w = SliceWriter::new(response_buf);
    write!(
        w,
        "HTTP/1.1 303 See Other\r\n\
         Location: /\r\n\
         Content-Length: 0\r\n\
         Connection: close\r\n\r\n"
    )
    .map_err(|_| HttpError::BufferTooSmall)?;

    Ok(w.written())
}

fn write_not_found(response_buf: &mut [u8]) -> Result<usize, HttpError> {
    let mut w = SliceWriter::new(response_buf);
    write!(
        w,
        "HTTP/1.1 404 Not Found\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Connection: close\r\n\r\n\
         404 Not Found"
    )
    .map_err(|_| HttpError::BufferTooSmall)?;

    Ok(w.written())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::led::LedState;
    use crate::mode::PulseDuration;

    #[test]
    fn get_root_renders_html_control_panel() {
        let mut sched = BlinkScheduler::new(BlinkMode::Slow);
        let mut buf = [0u8; 4096];
        let req = b"GET / HTTP/1.1\r\nHost: 192.168.4.1\r\n\r\n";

        let len = handle_http_request(req, &mut sched, &mut buf).unwrap();
        let resp = core::str::from_utf8(&buf[..len]).unwrap();

        assert!(resp.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(resp.contains("NodeMCU ESP8266 / ESP32 Blinker Hotspot"));
        assert!(resp.contains("Slow Blink (1000 ms)"));
    }

    #[test]
    fn set_endpoint_switches_all_modes_and_redirects_or_returns_json() {
        let mut sched = BlinkScheduler::new(BlinkMode::Slow);
        let mut buf = [0u8; 1024];

        // Switch to SOS with redirect
        let req_sos = b"GET /set?mode=sos HTTP/1.1\r\n\r\n";
        let len = handle_http_request(req_sos, &mut sched, &mut buf).unwrap();
        let resp = core::str::from_utf8(&buf[..len]).unwrap();
        assert!(resp.starts_with("HTTP/1.1 303 See Other\r\nLocation: /"));
        assert_eq!(sched.mode(), BlinkMode::Sos);

        // Switch to Adjustable with AJAX JSON response
        let req_adj = b"GET /set?mode=adjustable&on_ms=250&off_ms=750&ajax=1 HTTP/1.1\r\n\r\n";
        let len = handle_http_request(req_adj, &mut sched, &mut buf).unwrap();
        let resp = core::str::from_utf8(&buf[..len]).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK\r\nContent-Type: application/json"));
        assert!(resp.contains("\"mode\":\"adjustable\""));
        assert!(resp.contains("\"on_ms\":250,\"off_ms\":750"));
        assert_eq!(
            sched.mode(),
            BlinkMode::Adjustable {
                on_time: PulseDuration::new_clamped(250),
                off_time: PulseDuration::new_clamped(750),
            }
        );

        // Switch to Slowdown, Speedup, and Off
        for (slug, expected) in [
            ("slowdown", BlinkMode::Slowdown),
            ("speedup", BlinkMode::Speedup),
            ("off", BlinkMode::Off),
        ] {
            let mut req_buf = [0u8; 128];
            let mut w = SliceWriter::new(&mut req_buf);
            write!(w, "GET /set?mode={slug} HTTP/1.1\r\n\r\n").unwrap();
            let written = w.written();
            let req_bytes = &req_buf[..written];
            handle_http_request(req_bytes, &mut sched, &mut buf).unwrap();
            assert_eq!(sched.mode(), expected);
        }
        assert_eq!(sched.led_state(), LedState::Off);
    }

    #[test]
    fn api_state_returns_json_snapshot() {
        let mut sched = BlinkScheduler::new(BlinkMode::Fast);
        let mut buf = [0u8; 512];
        let req = b"GET /api/state HTTP/1.1\r\n\r\n";

        let len = handle_http_request(req, &mut sched, &mut buf).unwrap();
        let resp = core::str::from_utf8(&buf[..len]).unwrap();
        assert!(resp.contains("\"mode\":\"fast\""));
        assert!(resp.contains("\"led\":\"on\""));
        assert!(resp.contains("\"on_ms\":150,\"off_ms\":150"));
    }
}
