# ESP32 & WeMos/NodeMCU ESP8266 Multi-Mode LED Blinker + SoftAP Web UI

A `#![no_std]` Embedded Rust firmware architecture supporting both the **WeMos D1 / LoLin NodeMCU (`WiFi-ESP8266`)** and modern **ESP32 (`esp-hal`)** boards. Built according to strict safety, zero-panic, and hardware-abstraction rules (`AGENTS.md`).

---

## Supported Blink Modes (7 Presets)

All 7 modes are implemented in the hardware-agnostic `#![no_std]` domain crate (`crates/blinker-domain`) using checked millisecond arithmetic (`Milliseconds`, `PulseDuration`) with zero floating-point math or heap allocation:

| # | Mode | Timing Behavior |
| :--- | :--- | :--- |
| 1 | **Slow** | Symmetric `500 ms` ON / `500 ms` OFF |
| 2 | **Fast** | Symmetric `100 ms` ON / `100 ms` OFF |
| 3 | **SOS** | International Morse code (`... --- ...`): three `150 ms` dots, three `450 ms` dashes, three `150 ms` dots, followed by a `900 ms` inter-word gap |
| 4 | **Adjustable (`ms on/off`)** | User-configurable asymmetric `ON` (`10..=10000 ms`) and `OFF` (`10..=10000 ms`) durations via the Web UI |
| 5 | **Slowdown** | Frequency sweep starting fast (`50 ms` half-period) and lengthening by `+50 ms` each full cycle up to `800 ms` before wrapping |
| 6 | **Speedup** | Frequency sweep starting slow (`800 ms` half-period) and accelerating by `-50 ms` each full cycle down to `40 ms` before wrapping |
| 7 | **Off** | Drives the status LED continuously `LedState::Off` (`GPIO2` pulled HIGH on active-low WeMos/NodeMCU) |

Pressing the onboard **`FLASH` (`GPIO0` / `D3`)** button (debounced over `30 ms`) cycles through all 7 modes in order.

---

## Repository Structure

```text
esp32blinker/
├── AGENTS.md                        # Embedded Rust safety & Clean Code standards
├── Cargo.toml                       # Host workspace (blinker-domain + host-preview)
├── crates/
│   ├── blinker-domain/              # 100% #![no_std] portable state machine, active-low LED driver,
│   │                                # button debouncer, and zero-alloc HTTP/HTML parser/renderer
│   ├── bsp-esp8266/                 # Bare-metal WeMos/NodeMCU ESP8266 firmware (`esp8266-hal`)
│   │                                # Drives GPIO2 (D4) LED, GPIO0 (D3) FLASH button & UART0 HTTP control
│   ├── bsp-esp32/                   # Pure-Rust ESP32 firmware (`esp-hal` + `esp-wifi` SoftAP)
│   └── host-preview/                # Desktop simulator serving the exact no_std Web UI on 127.0.0.1:8080
└── esp8266-softap-host/             # PlatformIO SoftAP Wi-Fi bridge for WeMos/NodeMCU ESP8266
                                     # (SSID: "NodeMCU-Blinker" -> http://192.168.4.1)
```

---

## Quick Start

### 1. Run Host Unit Tests & Desktop Web UI Preview
Verify the `#![no_std]` domain state machine, active-low polarity encapsulation, and HTTP parser on your Mac:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Launch the interactive desktop preview server to test the embedded Web UI in your browser while watching virtual `GPIO2 (D4)` active-low transitions in the terminal:

```bash
cargo run -p host-preview
# Open http://127.0.0.1:8080 in your browser
```

---

### 2. Flash WeMos / LoLin NodeMCU (`WiFi-ESP8266`)

#### Option A: Full Wi-Fi Hotspot (`SSID: "NodeMCU-Blinker"`, `http://192.168.4.1`)
Because the legacy ESP8266's 802.11 Wi-Fi radio requires Espressif's closed-source C binary blobs (`libpp.a`, `libnet80211.a`, `libphy.a`, unsupported in bare-metal `esp8266-hal`), `esp8266-softap-host/` provides the SoftAP TCP listener on port 80 backed by the identical 7-mode scheduler and active-low `GPIO2` (`D4`) / `GPIO0` (`D3`) hardware drivers:

```bash
pio run -d esp8266-softap-host -t upload
pio device monitor -d esp8266-softap-host -b 115200
```
1. Connect your phone or laptop to the **`NodeMCU-Blinker`** Wi-Fi hotspot.
2. Open **`http://192.168.4.1`** in your browser to switch between **Slow**, **Fast**, **SOS**, **Adjustable (ms on/off)**, **Slowdown**, **Speedup**, and **Off**, or press the physical **`FLASH`** button (`D3` / `GPIO0`).

#### Option B: Pure Bare-Metal Rust (`crates/bsp-esp8266`)
Uses `esp8266-hal = "0.5.1"` and `blinker-domain` directly in `#![no_std]` Rust. Supports cycling all 7 modes via the physical `FLASH` button (`GPIO0` / `D3`) and accepts `GET /set?mode=sos HTTP/1.1` or `GET /set?mode=adjustable&on=120&off=600 HTTP/1.1` commands over USB Serial (`115200` baud):

```bash
# Requires espup v1.80.0.0 and cargo-espflash v2.1.0 (see AGENTS.md §1 Profile B)
espup install --toolchain-version 1.80.0.0
cargo install cargo-espflash --version 2.1.0

cargo +esp espflash flash --manifest-path crates/bsp-esp8266/Cargo.toml --monitor
```

---

### 3. Flash Modern ESP32 (`crates/bsp-esp32`)
On ESP32 (`esp-hal` + `esp-wifi`), both the 802.11 SoftAP and the `blinker-domain` state machine run in pure `#![no_std]` Rust:

```bash
cargo +esp run --manifest-path crates/bsp-esp32/Cargo.toml --release
```
