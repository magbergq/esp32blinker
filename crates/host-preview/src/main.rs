//! Desktop host preview server (`http://127.0.0.1:8080`) for the `#![no_std]` [`blinker_domain`] crate.
//!
//! Runs the exact same zero-heap [`BlinkScheduler`], [`StatusLed`], and [`handle_http_request`]
//! state machine used on the WeMos/NodeMCU ESP8266 and ESP32, rendering live `GPIO2 (D4)`
//! active-low hardware pin transitions in the terminal while serving the mobile Web UI.

use blinker_domain::{
    handle_http_request, BlinkMode, BlinkScheduler, DigitalOutput, LedState, Milliseconds,
    Polarity, StatusLed,
};
use std::convert::Infallible;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

/// Simulated WeMos / NodeMCU `GPIO2` (`D4`) active-low hardware output pin.
struct VirtualWemosGpio2 {
    electrical_low: bool,
}

impl VirtualWemosGpio2 {
    const fn new() -> Self {
        Self {
            electrical_low: false,
        }
    }
}

impl DigitalOutput for VirtualWemosGpio2 {
    type Error = Infallible;

    fn drive_high(&mut self) -> Result<(), Self::Error> {
        if self.electrical_low {
            self.electrical_low = false;
            println!("  [GPIO2 / D4] Electrical: HIGH (3.3V) -> Onboard LED: OFF");
        }
        Ok(())
    }

    fn drive_low(&mut self) -> Result<(), Self::Error> {
        if !self.electrical_low {
            self.electrical_low = true;
            println!("  [GPIO2 / D4] Electrical: LOW  (0.0V) -> Onboard LED: ON  *");
        }
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind_addr = "127.0.0.1:8080";
    let listener = TcpListener::bind(bind_addr)?;
    listener.set_nonblocking(true)?;

    let virtual_pin = VirtualWemosGpio2::new();
    let mut status_led = StatusLed::new(virtual_pin, Polarity::ActiveLow, LedState::Off)?;
    let mut scheduler = BlinkScheduler::new(BlinkMode::Slow);

    println!("==============================================================");
    println!(" WeMos ESP8266 / ESP32 Blinker — Desktop Host Preview");
    println!(" Web UI listening on: http://{bind_addr}");
    println!(" Initial mode:        {:?}", scheduler.mode());
    println!("==============================================================");

    let tick_interval = Duration::from_millis(10);
    let mut last_tick = Instant::now();
    let mut rx_buf = [0u8; 1024];
    let mut tx_buf = [0u8; 2048];

    loop {
        if let Ok((mut stream, _peer)) = listener.accept() {
            service_http_client(&mut stream, &mut scheduler, &mut rx_buf, &mut tx_buf);
        }

        let now = Instant::now();
        let elapsed = now.duration_since(last_tick);
        if elapsed >= tick_interval {
            last_tick = now;
            let delta_ms = u32::try_from(elapsed.as_millis()).unwrap_or(10);
            let desired_state = scheduler.tick(Milliseconds::from_ms(delta_ms));
            let _ = status_led.set(desired_state);
        }

        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Reads a single non-blocking HTTP request from `stream` and writes back the formatted response.
fn service_http_client(
    stream: &mut std::net::TcpStream,
    scheduler: &mut BlinkScheduler,
    rx_buf: &mut [u8],
    tx_buf: &mut [u8],
) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
    let Ok(read_len) = stream.read(rx_buf) else {
        return;
    };
    if read_len == 0 {
        return;
    }
    let Some(req_slice) = rx_buf.get(..read_len) else {
        return;
    };

    let prev_mode = scheduler.mode();
    let Ok(written) = handle_http_request(req_slice, scheduler, tx_buf) else {
        return;
    };
    if let Some(resp_slice) = tx_buf.get(..written) {
        let _ = stream.write_all(resp_slice);
        let _ = stream.flush();
    }
    if scheduler.mode() != prev_mode {
        println!(">> Web UI switched mode -> {:?}", scheduler.mode());
    }
}
