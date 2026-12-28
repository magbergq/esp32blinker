//! Embedded zero-allocation HTML/CSS/JS control panel for the Wi-Fi SoftAP hotspot.
//!
//! Renders a responsive single-page dashboard directly into a caller-supplied
//! `&mut [u8]` slice using `core::fmt::Write`, requiring zero heap allocations (`no_std`).

use core::fmt::{self, Write};

use crate::http::{HttpError, SliceWriter};
use crate::mode::PulseDuration;
use crate::scheduler::BlinkScheduler;

/// Renders a complete `HTTP/1.1 200 OK` HTML control panel response into `response_buf`.
///
/// # Errors
///
/// Returns [`HttpError::BufferTooSmall`] if `response_buf` cannot hold the rendered page.
pub fn render_dashboard(
    scheduler: &BlinkScheduler,
    response_buf: &mut [u8],
) -> Result<usize, HttpError> {
    let mode = scheduler.mode();
    let (on_dur, off_dur) = scheduler.current_phase_durations();
    let (adj_on, adj_off) = match mode {
        crate::mode::BlinkMode::Adjustable { on_time, off_time } => {
            (on_time.as_u32(), off_time.as_u32())
        }
        _ => (
            on_dur.as_u32().max(PulseDuration::DEFAULT_MS),
            off_dur.as_u32().max(PulseDuration::DEFAULT_MS),
        ),
    };

    let mut writer = SliceWriter::new(response_buf);
    write_dashboard_html(
        &mut writer,
        mode.name(),
        mode.label(),
        scheduler.led_state().as_str(),
        on_dur.as_u32(),
        off_dur.as_u32(),
        adj_on,
        adj_off,
    )
    .map_err(|_| HttpError::BufferTooSmall)?;

    Ok(writer.written())
}

#[allow(clippy::too_many_arguments)]
fn write_dashboard_html(
    w: &mut SliceWriter<'_>,
    mode_name: &str,
    mode_label: &str,
    led_state: &str,
    on_ms: u32,
    off_ms: u32,
    adj_on: u32,
    adj_off: u32,
) -> fmt::Result {
    write!(
        w,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n\
<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>NodeMCU ESP8266 / ESP32 Blinker Hotspot</title>\
<style>\
*{{box-sizing:border-box;font-family:system-ui,sans-serif}}\
body{{margin:0;padding:16px;background:#0f172a;color:#f8fafc;max-width:520px;margin-inline:auto}}\
h1{{font-size:1.3rem;margin:0 0 4px;color:#38bdf8}}\
.sub{{font-size:.82rem;color:#94a3b8;margin-bottom:14px}}\
.card{{background:#1e293b;border:1px solid #334155;border-radius:12px;padding:14px;margin-bottom:14px}}\
.row{{display:flex;justify-content:space-between;align-items:center;gap:8px}}\
.badge{{padding:5px 10px;border-radius:99px;font-weight:700;font-size:.82rem;background:#0284c7;color:#fff}}\
.grid{{display:grid;grid-template-columns:1fr 1fr;gap:8px;margin-top:10px}}\
button{{width:100%;padding:11px;border-radius:8px;border:1px solid #475569;background:#0f172a;color:#f8fafc;font-weight:600;cursor:pointer}}\
button:hover{{border-color:#38bdf8}}\
.off{{border-color:#ef4444;color:#fca5a5}}\
.apply{{background:#0284c7;border-color:#38bdf8;margin-top:10px}}\
label{{display:block;font-size:.82rem;color:#94a3b8;margin-top:8px}}\
input{{width:100%;padding:9px;border-radius:8px;border:1px solid #475569;background:#0f172a;color:#fff;margin-top:4px}}\
</style></head><body>\
<h1>NodeMCU ESP8266 / ESP32 Blinker Hotspot</h1>\
<div class=\"sub\">GPIO2 (D4 Active-Low) Status LED Controller</div>\
<div class=\"card\"><div class=\"row\">\
<div><div style=\"font-size:.78rem;color:#94a3b8\">Active Mode</div>\
<div id=\"mode-label\" style=\"font-weight:700\">{mode_label}</div></div>\
<span id=\"mode-badge\" class=\"badge\">{mode_name} ({led_state})</span></div>\
<div style=\"margin-top:8px;font-size:.84rem;color:#94a3b8\">\
Timing: <strong id=\"on-ms\" style=\"color:#fff\">{on_ms}</strong> ms ON / \
<strong id=\"off-ms\" style=\"color:#fff\">{off_ms}</strong> ms OFF</div></div>\
<div class=\"card\"><strong>Preset Blink Modes</strong>\
<form method=\"GET\" action=\"/set\" class=\"grid\">\
<button type=\"submit\" name=\"mode\" value=\"slow\" onclick=\"return setMode('slow')\">Slow (1.0s)</button>\
<button type=\"submit\" name=\"mode\" value=\"fast\" onclick=\"return setMode('fast')\">Fast (150ms)</button>\
<button type=\"submit\" name=\"mode\" value=\"sos\" onclick=\"return setMode('sos')\">SOS (... --- ...)</button>\
<button type=\"submit\" name=\"mode\" value=\"slowdown\" onclick=\"return setMode('slowdown')\">Slowdown Ramp</button>\
<button type=\"submit\" name=\"mode\" value=\"speedup\" onclick=\"return setMode('speedup')\">Speedup Ramp</button>\
<button type=\"submit\" name=\"mode\" value=\"off\" class=\"off\" onclick=\"return setMode('off')\">Shut Off LED</button>\
</form></div>\
<div class=\"card\"><strong>Adjustable Mode (20-60000 ms)</strong>\
<form method=\"GET\" action=\"/set\" onsubmit=\"return applyAdj(event)\">\
<input type=\"hidden\" name=\"mode\" value=\"adjustable\">\
<label>ON Duration (ms)<input id=\"in-on\" type=\"number\" name=\"on_ms\" min=\"20\" max=\"60000\" value=\"{adj_on}\" required></label>\
<label>OFF Duration (ms)<input id=\"in-off\" type=\"number\" name=\"off_ms\" min=\"20\" max=\"60000\" value=\"{adj_off}\" required></label>\
<button type=\"submit\" class=\"apply\">Apply Adjustable Timing</button>\
</form></div>\
<script>\
function u(s){{document.getElementById('mode-label').textContent=s.label;document.getElementById('mode-badge').textContent=s.mode+' ('+s.led+')';document.getElementById('on-ms').textContent=s.on_ms;document.getElementById('off-ms').textContent=s.off_ms}}\
function setMode(m){{fetch('/set?mode='+m+'&ajax=1').then(r=>r.json()).then(u).catch(()=>location.href='/set?mode='+m);return false}}\
function applyAdj(e){{e.preventDefault();var a=document.getElementById('in-on').value,b=document.getElementById('in-off').value;fetch('/set?mode=adjustable&on_ms='+a+'&off_ms='+b+'&ajax=1').then(r=>r.json()).then(u).catch(()=>e.target.submit());return false}}\
</script></body></html>"
    )
}
