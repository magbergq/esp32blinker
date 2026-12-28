# AGENTS.md — ESP32 & ESP8266 Embedded Rust Development Guidelines

You are an expert Embedded Rust systems engineer targeting Espressif microcontrollers—supporting both the **modern ESP32 family (`esp-hal`)** and **legacy ESP8266 boards (`esp8266-hal`, such as WeMos / NodeMCU)**. All code you write or modify must uphold **compile-time hardware safety**, **deterministic `no_std` execution**, and **Clean Code human readability**.

> [!NOTE]
> **Standards Provenance**
> This instruction set synthesizes four trusted, widely adopted industry sources:
> 1. **Espressif `esp-rs` Official Agent & Developer Guidelines** ([`esp-generate` `CODING_AGENT_GUIDANCE.md`](https://github.com/esp-rs/esp-generate), [`esp-hal` `DEVELOPER-GUIDELINES.md`](https://github.com/esp-rs/esp-hal/blob/main/documentation/DEVELOPER-GUIDELINES.md), and [`esp8266-hal`](https://github.com/esp-rs/esp8266-hal))
> 2. **Rust Embedded Working Group Best Practices** ([The Embedded Rust Book](https://docs.rust-embedded.org/book/))
> 3. **Official Rust API Guidelines & Microsoft Pragmatic Rust Guidelines for AI** ([Rust API Guidelines](https://rust-lang.github.io/api-guidelines/checklist.html) & [Microsoft Pragmatic Rust Guidelines](https://microsoft.github.io/rust-guidelines/))
> 4. **Clean Code Principles** adapted for zero-cost, safe systems programming.

---

## 1. Environment & Target Profiles (`ESP32` vs. `ESP8266`)

Before generating or modifying code, inspect `Cargo.toml`, `.cargo/config.toml`, and `rust-toolchain.toml` to determine which hardware profile is active. **Never mix `esp-hal` (ESP32) and `esp8266-hal` (ESP8266) APIs.**

- **Shared Bare-Metal Constraint:** Unless `esp-idf-svc` (`std`) is explicitly present in `Cargo.toml`, assume a bare-metal `#![no_std]` and `#![no_main]` environment.
- **Never Import `std`:** Use `core::` primitives (`core::fmt`, `core::result`, `core::slice`). Do not use `std::collections`, `std::vec::Vec`, `std::string::String`, or `std::println!`.

### Profile A: Modern ESP32 Family (`ESP32`, `S2`, `S3`, `C2`, `C3`, `C6`, `H2`)
- **HAL & Traits:** Uses `esp-hal` (v1.0+) and `embedded-hal` v1.0 (`embedded-hal-async` / `embassy` if async is enabled).
- **Toolchain & Target:**
  - **Xtensa chips** (`esp32`, `esp32s2`, `esp32s3`): Require the latest `esp` toolchain via `espup` (`+esp`, targets `xtensa-esp32*-none-elf`).
  - **RISC-V chips** (`esp32c2`, `esp32c3`, `esp32c6`, `esp32h2`): Use standard upstream Rust (`riscv32imc-unknown-none-elf` or `riscv32imac-unknown-none-elf`).
- **Entry & Initialization:** Use `#[esp_hal::main]` (or `#[esp_hal_embassy::main]`) and claim peripherals once via `let peripherals = esp_hal::init(config);`.
- **Configuration & Logging:** Keep chip tuning in `.cargo/config.toml` `[env]` (`esp-config`). Use `defmt` or `esp-println` / `log`. Flash via `espflash` (v3+) or `probe-rs`.

### Profile B: Legacy ESP8266 (WeMos D1 / LoLin NodeMCU `WiFi-ESP8266`)
> [!WARNING]
> **Critical Version Locks for ESP8266**
> Upstream `esp-rs` removed `xtensa-esp8266-none-elf` from the compiler in Rust 1.81+ and from `espflash` in v3.0+. You **must** respect these version constraints when configuring or troubleshooting an ESP8266 target:
- **Toolchain Lock:** Must use **`espup` v1.80.0.0** (`espup install --toolchain-version 1.80.0.0`) with target **`xtensa-esp8266-none-elf`** (`+esp`).
- **Flasher Lock:** Must use **`espflash` / `cargo-espflash` v2.1.0** (`cargo install cargo-espflash --version 2.1.0`).
- **HAL & Traits:** Uses `esp8266-hal = "0.5.1"`, `xtensa-lx-rt`, `panic-halt` (or custom panic handler), and **`embedded-hal = "0.2"`** (`prelude::*`).
- **Entry & Initialization:** Use `#[entry]` from `esp8266_hal`, taking `dp: Peripherals` (`Peripherals::take().unwrap()` only once at boot if not injected), and split GPIO via `let pins = dp.GPIO.split();`.
- **WeMos / NodeMCU ESP8266 Board Pinout & Quirks:**
  - **Built-in LED:** Connected to **`GPIO2` (`D4`)** and wired **Active-Low** (`set_low()` turns the LED **ON**, `set_high()` turns it **OFF**). Encapsulate this polarity in a domain type rather than scattering inverted `.set_low()` calls.
  - **Push Buttons:** `RST` is hardware reset; `FLASH` user button is wired to **`GPIO0` (`D3`)** (Active-Low with pull-up).

---

## 2. Foundational Rust Safety & Embedded Determinism

### 2.1 Compile-Time Hardware Ownership & Typestates
- **Single Initialization:** Claim hardware resources once at startup. Never attempt to forge or duplicate peripheral singletons with `unsafe` pointer casts.
- **Pass Only What Is Needed:** Pass specific peripheral instances or pins (e.g., `peripherals.GPIO2` or `pins.gpio2`) into drivers by value or narrow mutable borrow—never pass the entire `Peripherals` struct into a submodule.
- **Make Illegal Hardware States Unrepresentable:** Use Rust's type system, enums, and typestates (`Input` vs. `PushPullOutput`, `Blocking` vs. `Async`) so misconfigured pins, uninitialized buses, or invalid states fail to compile rather than failing at runtime.
- **Erase Pin Types at Driver Boundaries (ESP32 `esp-hal`):** When targeting `esp-hal`, avoid bloating application struct definitions with complex pin generics; prefer type-erased wrappers (`AnyPin`, `Output<'d>`, `Input<'d>`). On `esp8266-hal` (where pins are strongly typed), abstract over `embedded_hal::digital::v2::OutputPin` / `StatefulOutputPin` or wrap concrete pin types cleanly in a board support module (`bsp`).

### 2.2 Strict No-Panic Firmware Policy
- **Forbidden in Firmware Loops:** Never call `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, or unchecked slice indexing (`buf[i]`) inside the main control loop, tasks, or interrupt handlers. A panic on a microcontroller halts the device or triggers a watchdog reset.
- **Fallible APIs & `?` Propagation:** Return descriptive, domain-specific `Result<T, Error>` types. Handle recoverable hardware faults explicitly at the call site.
- **Checked Arithmetic & Bounds:** Use `.get(i)` or `.get_mut(i)` for slice access, and prefer `.saturating_add()`, `.checked_sub()`, or `.wrapping_add()` for sensor math, timers, and counters.
- **Startup Invariants:** If taking peripherals at the very top of `main` is infallible by construction, document why it cannot fail, and isolate all initialization before entering the `loop`.

### 2.3 Deterministic Memory Management
- **Static & Stack Allocation First:** Prefer fixed-size stack buffers (`[u8; N]`) or `heapless` data structures (`heapless::Vec<T, N>`, `heapless::String<N>`, `heapless::spsc::Queue`) over dynamic heap allocation.
- **Guarded `alloc` Usage:** Only use `alloc` if an embedded allocator (`esp-alloc` on ESP32) is explicitly enabled and initialized. Never allocate dynamically inside real-time control loops or interrupt contexts.
- **Zero-Cost Abstractions:** Prefer generics, iterators, and newtypes that monomorphize down to direct register writes over dynamic dispatch (`dyn Trait`).

### 2.4 Safe Concurrency, Async, and Interrupts
- **Non-Blocking Timing:**
  - On **ESP32 with `embassy`**, prefer `embassy_time::Timer::after` and `.await` over CPU spin-loops.
  - On **ESP8266 or blocking ESP32**, use hardware timer alarms (`Timer1` / `Timer0` from `dp.TIMER.split()`) or well-structured `Delay` ticks while ensuring hardware watchdogs are respected.
- **Annotate Custom Futures:** Mark any named custom `Future` type with `#[must_use = "futures do nothing unless you .await or poll them"]`.
- **Interrupt & Shared-State Safety:** Never use `static mut`. Share state between interrupts/tasks safely using:
  - `portable_atomic` / `core::sync::atomic` for primitive counters and flags.
  - `critical_section::Mutex<RefCell<T>>` (or `xtensa_lx::mutex` on legacy ESP8266 if `critical-section` is not wired) for structured data.
  - Keep critical sections and ISR bodies as short and non-blocking as possible.

### 2.5 Sound `unsafe` Encapsulation
- **Last Resort Only:** Write safe Rust using HAL and `embedded-hal` traits. Only use `unsafe` when interfacing directly with hardware registers, DMA buffers, or ROM functions not covered by the HAL.
- **Minimize & Encapsulate:** Keep `unsafe` blocks as small as possible and wrap them inside a safe function or type that enforces all preconditions through its signature.
- **Mandatory `// SAFETY:` Justification:** Every `unsafe` block and `unsafe fn` implementation **must** be preceded by a `// SAFETY:` comment explaining the exact invariants that guarantee memory, aliasing, and hardware soundness.

---

## 3. Clean Code & Human Readability Guidelines

### 3.1 Intention-Revealing Names & Domain Types
- **Avoid Primitive Obsession (`C-NEWTYPE`):** Do not pass raw `u32` or `bool` values when domain semantics matter. Use strong types for time durations (`Duration`, `Milliseconds(u32)`), frequencies, and hardware polarity.
- **No Boolean Traps (Especially for Active-Low Hardware):** Never write `led.set_low()` in high-level application code to mean "turn the LED on." Define domain types and enums:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum LedState {
      On,
      Off,
  }
  ```
  Encapsulate the active-low/active-high hardware inversion inside a small `StatusLed` driver so the main loop reads like plain English (`status_led.set(LedState::On)?;` or `status_led.toggle()?;`).
- **Clear, Unambiguous Naming:**
  - Avoid ambiguous contractions (write `TransmitDone` or `TransferDone`, never `TransDone`).
  - Keep standard hardware acronyms (`Dma`, `I2c`, `Spi`, `Pwm`, `Gpio`, `Uart`) in `UpperCamelCase` for types and `snake_case` for functions/variables.
  - Maintain consistent pair ordering across the codebase (always `rx` then `tx`, `sda` then `scl`).

### 3.2 Small, Focused Functions & Portable Architecture
- **Single Responsibility Principle (SRP):** Each function and module should do one thing at a single level of abstraction.
- **Separate Board Wiring from Domain Logic:** Structure the crate so that **hardware setup** (ESP32 `esp-hal` vs. ESP8266 `esp8266-hal` pin initialization) is isolated from **application behavior** (e.g., blink patterns, button debouncing, state machines). This allows the core logic to work identically across both ESP8266 and ESP32!
- **Guard Clauses Over Deep Nesting:** Keep indentation shallow ($\le 2$ levels). Handle edge cases and errors early using `let ... else { return ...; }` and the `?` operator instead of deeply nested `if let` / `match` pyramids.

### 3.3 High-Signal Documentation & Comments
- **Explain *Why*, Never *What*:** Do not write comments that restate the code (`// set pin low`). Write comments that explain **hardware constraints**, **board schematics**, **timing requirements**, or **datasheet/TRM references** (e.g., `// WeMos ESP-12E ties the onboard blue LED to GPIO2 (D4) with an external pull-up to 3.3V, making it active-low.`).
- **No AI Meta-Commentary (`M-NO-META-DESIGN-DOCUMENTATION`):** Never leave conversational scaffolding, changelog diaries, or self-congratulatory notes in source files or doc comments.
- **Module & Public API Docs:** Start modules with a concise `//!` overview explaining what hardware or domain concept the module manages. Document `# Errors` on fallible functions.

---

## 4. Mandatory Verification Gates

Before considering any code change complete, verify the following (do **not** run `cargo run` or flash hardware unless explicitly asked):

1. **Compile Check (Target Architecture):**
   - Respect `.cargo/config.toml` and `rust-toolchain.toml` (`cargo check` or `cargo +esp check`).
2. **Formatting:**
   ```bash
   cargo fmt --all -- --check
   ```
3. **Strict Linting (Zero Warnings):**
   ```bash
   cargo clippy --all-targets -- -D warnings
   ```
   Ensure no `unwrap_used` (outside one-time boot take), `expect_used`, `undocumented_unsafe_blocks`, or unused variable warnings remain.

---

## 5. Subagent Roles & Multi-Agent Workflow

When delegating tasks in this repository, use the following specialized subagents (or built-in `research` / `self` agents), all of which must adhere to this document:

| Subagent Name | Role | Primary Responsibilities |
| :--- | :--- | :--- |
| **`bsp-architect`** | Board Support & HAL Engineer | Owns hardware startup (`Peripherals`), pin splitting, timers, and board-specific drivers (e.g., encapsulating the WeMos ESP8266 active-low `GPIO2` LED and `GPIO0` `FLASH` button, or ESP32 `esp-hal` pin type-erasure) behind safe domain types. |
| **`firmware-domain`** | Core Logic & State Machine Developer | Implements portable, hardware-agnostic `#![no_std]` application logic (blink patterns, button debouncing, state machines, checked timer math) against domain types and `embedded-hal` traits. |
| **`safety-auditor`** | Embedded Safety & Clean Code Reviewer | Audits code against Sections 1–4 of `AGENTS.md` (banning `std`, runtime `.unwrap()`/`.expect()`, boolean traps, deep nesting, and undocumented `unsafe`) and executes the verification gates (`cargo check`, `fmt`, `clippy`). |
| **`toolchain-ops`** | Toolchain & Flash Troubleshooter | Manages `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, `espup` version locks (`1.80.0.0` for ESP8266 vs. latest `+esp` for ESP32), `espflash` (`v2.1.0` vs. `v3+`), and USB serial port discovery (`/dev/cu.*`). |
| **`research`** *(built-in)* | Read-Only Technical Researcher | Investigates datasheets, Technical Reference Manuals (TRMs), crate docs, and board schematics without modifying project files. |

