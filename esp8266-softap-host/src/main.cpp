/**
 * WeMos / LoLin NodeMCU (ESP8266) SoftAP Wi-Fi Host Wrapper
 *
 * WHY THIS C/ARDUINO BRIDGE EXISTS FOR ESP8266:
 * Bare-metal `esp8266-hal` (`crates/bsp-esp8266`) drives GPIO, timers, and UART in 100% pure
 * `#![no_std]` Rust, but the ESP8266's 802.11 Wi-Fi peripheral requires Espressif's proprietary
 * C binary blobs (`libpp.a`, `libnet80211.a`, `libphy.a`). Modern ESP32 chips (`crates/bsp-esp32`)
 * do not have this limitation because `esp-wifi` supports ESP32 natively in pure Rust.
 *
 * This host wrapper brings up the Wi-Fi SoftAP (`SSID: "NodeMCU-Blinker"`, `http://192.168.4.1`)
 * on the NodeMCU ESP8266, encapsulates the active-low `GPIO2` (`D4`) LED and active-low `GPIO0`
 * (`D3`) `FLASH` button, and runs the exact 7-mode `BlinkScheduler` + HTTP control contract
 * shared with `crates/blinker-domain`.
 */

#include <Arduino.h>
#include <ESP8266WiFi.h>
#include "blinker_ffi.h"

namespace {

constexpr char kApSsid[] = "NodeMCU-Blinker";
constexpr uint16_t kHttpPort = 80;

// WeMos / NodeMCU ESP-12E pin wiring:
// - D4 (GPIO2) is wired to the onboard blue LED cathode (Active-Low: LOW = ON, HIGH = OFF).
// - D3 (GPIO0) is wired to the onboard FLASH button with an external pull-up (Active-Low).
constexpr uint8_t kOnboardLedPin = 2;
constexpr uint8_t kFlashButtonPin = 0;

constexpr uint32_t kTickSliceMs = 10;
constexpr uint32_t kDebounceWindowMs = 30;

// SOS Morse pattern timings in milliseconds (3 dots, 3 dashes, 3 dots + word gap):
constexpr uint16_t kSosDurationsMs[18] = {
    200, 200, 200, 200, 200, 200,  // S (...)
    600, 200, 600, 200, 600, 200,  // O (---)
    200, 200, 200, 200, 200, 1400  // S (...) + inter-word gap
};

struct BlinkSchedulerState {
    BlinkModeTag mode = BLINK_MODE_SLOW;
    uint32_t elapsed_in_phase_ms = 0;
    uint8_t step_index = 0;
    uint32_t sweep_period_ms = 100;
    uint32_t custom_on_ms = 500;
    uint32_t custom_off_ms = 500;
    LedLogicalState current_led = LED_STATE_OFF;

    void set_mode(BlinkModeTag next) {
        mode = next;
        elapsed_in_phase_ms = 0;
        step_index = 0;
        if (next == BLINK_MODE_SLOWDOWN) {
            sweep_period_ms = 100;
            current_led = LED_STATE_ON;
        } else if (next == BLINK_MODE_SPEEDUP) {
            sweep_period_ms = 1500;
            current_led = LED_STATE_ON;
        } else if (next == BLINK_MODE_OFF) {
            current_led = LED_STATE_OFF;
        } else {
            current_led = LED_STATE_ON;
        }
    }

    void cycle_preset() {
        switch (mode) {
            case BLINK_MODE_SLOW:       set_mode(BLINK_MODE_FAST); break;
            case BLINK_MODE_FAST:       set_mode(BLINK_MODE_SOS); break;
            case BLINK_MODE_SOS:        set_mode(BLINK_MODE_ADJUSTABLE); break;
            case BLINK_MODE_ADJUSTABLE: set_mode(BLINK_MODE_SLOWDOWN); break;
            case BLINK_MODE_SLOWDOWN:   set_mode(BLINK_MODE_SPEEDUP); break;
            case BLINK_MODE_SPEEDUP:    set_mode(BLINK_MODE_OFF); break;
            case BLINK_MODE_OFF:        set_mode(BLINK_MODE_SLOW); break;
        }
    }

    LedLogicalState tick(uint32_t delta_ms) {
        if (mode == BLINK_MODE_OFF) {
            current_led = LED_STATE_OFF;
            return current_led;
        }

        elapsed_in_phase_ms += delta_ms;

        switch (mode) {
            case BLINK_MODE_SLOW: {
                if (elapsed_in_phase_ms >= 1000) {
                    elapsed_in_phase_ms %= 1000;
                    current_led = (current_led == LED_STATE_ON) ? LED_STATE_OFF : LED_STATE_ON;
                }
                break;
            }
            case BLINK_MODE_FAST: {
                if (elapsed_in_phase_ms >= 150) {
                    elapsed_in_phase_ms %= 150;
                    current_led = (current_led == LED_STATE_ON) ? LED_STATE_OFF : LED_STATE_ON;
                }
                break;
            }
            case BLINK_MODE_SOS: {
                uint16_t target_ms = kSosDurationsMs[step_index % 18];
                if (elapsed_in_phase_ms >= target_ms) {
                    elapsed_in_phase_ms = 0;
                    step_index = (step_index + 1) % 18;
                    current_led = (step_index % 2 == 0) ? LED_STATE_ON : LED_STATE_OFF;
                }
                break;
            }
            case BLINK_MODE_ADJUSTABLE: {
                uint32_t phase_limit = (current_led == LED_STATE_ON) ? custom_on_ms : custom_off_ms;
                if (phase_limit < 20) {
                    phase_limit = 20;
                }
                if (elapsed_in_phase_ms >= phase_limit) {
                    elapsed_in_phase_ms = 0;
                    current_led = (current_led == LED_STATE_ON) ? LED_STATE_OFF : LED_STATE_ON;
                }
                break;
            }
            case BLINK_MODE_SLOWDOWN: {
                if (elapsed_in_phase_ms >= sweep_period_ms) {
                    elapsed_in_phase_ms = 0;
                    if (current_led == LED_STATE_ON) {
                        current_led = LED_STATE_OFF;
                    } else {
                        current_led = LED_STATE_ON;
                        sweep_period_ms = (sweep_period_ms + 100 > 1500) ? 100 : (sweep_period_ms + 100);
                    }
                }
                break;
            }
            case BLINK_MODE_SPEEDUP: {
                if (elapsed_in_phase_ms >= sweep_period_ms) {
                    elapsed_in_phase_ms = 0;
                    if (current_led == LED_STATE_ON) {
                        current_led = LED_STATE_OFF;
                    } else {
                        current_led = LED_STATE_ON;
                        sweep_period_ms = (sweep_period_ms <= 100) ? 1500 : (sweep_period_ms - 100);
                    }
                }
                break;
            }
            case BLINK_MODE_OFF:
                current_led = LED_STATE_OFF;
                break;
        }
        return current_led;
    }

    const char* mode_label() const {
        switch (mode) {
            case BLINK_MODE_SLOW:       return "Slow Blink (1000 ms)";
            case BLINK_MODE_FAST:       return "Fast Blink (150 ms)";
            case BLINK_MODE_SOS:        return "SOS Morse (... --- ...)";
            case BLINK_MODE_ADJUSTABLE: return "Adjustable Timing";
            case BLINK_MODE_SLOWDOWN:   return "Slowdown Ramp (100 -> 1500 ms)";
            case BLINK_MODE_SPEEDUP:    return "Speedup Ramp (1500 -> 100 ms)";
            case BLINK_MODE_OFF:        return "Shut Off (LED Off)";
        }
        return "Slow Blink (1000 ms)";
    }
};

// Encapsulates active-low GPIO2 (D4) LED polarity so loop code uses LedLogicalState.
void write_status_led(LedLogicalState state) {
    digitalWrite(kOnboardLedPin, (state == LED_STATE_ON) ? LOW : HIGH);
}

// Encapsulates active-low GPIO0 (D3) FLASH button polarity.
bool is_flash_button_pressed() {
    return digitalRead(kFlashButtonPin) == LOW;
}

WiFiServer g_server(kHttpPort);
BlinkSchedulerState g_scheduler;
uint32_t g_last_tick_ms = 0;
bool g_button_stable_pressed = false;
bool g_button_raw_pressed = false;
uint32_t g_button_debounce_ms = 0;

uint32_t parse_query_u32(const String& line, const char* key, uint32_t fallback, uint32_t min_v, uint32_t max_v) {
    int idx = line.indexOf(key);
    if (idx < 0) {
        return fallback;
    }
    idx += static_cast<int>(strlen(key));
    uint32_t val = 0;
    bool found_digit = false;
    while (idx < static_cast<int>(line.length())) {
        char c = line.charAt(idx);
        if (c < '0' || c > '9') {
            break;
        }
        found_digit = true;
        val = val * 10 + static_cast<uint32_t>(c - '0');
        if (val > max_v) {
            val = max_v;
        }
        idx++;
    }
    if (!found_digit) {
        return fallback;
    }
    if (val < min_v) {
        return min_v;
    }
    return val;
}

void send_html_dashboard(WiFiClient& client) {
    char html[1900];
    snprintf(
        html,
        sizeof(html),
        "HTTP/1.1 200 OK\r\n"
        "Content-Type: text/html; charset=utf-8\r\n"
        "Connection: close\r\n\r\n"
        "<!doctype html><html><head><meta charset='utf-8'>"
        "<meta name='viewport' content='width=device-width,initial-scale=1'>"
        "<title>NodeMCU ESP8266 Blinker</title>"
        "<style>"
        "body{font-family:system-ui,sans-serif;background:#0f172a;color:#f8fafc;max-width:480px;margin:0 auto;padding:18px}"
        ".card{background:#1e293b;border-radius:12px;padding:16px;margin-bottom:14px;border:1px solid #334155}"
        "h1{font-size:1.3rem;margin:0 0 8px;color:#38bdf8}"
        ".badge{display:inline-block;padding:6px 10px;border-radius:8px;background:#0284c7;font-weight:700}"
        ".grid{display:grid;grid-template-columns:1fr 1fr;gap:10px;margin-top:12px}"
        "a.btn,button{display:block;text-align:center;padding:12px;border-radius:8px;background:#334155;color:#fff;text-decoration:none;font-weight:600;border:none;cursor:pointer}"
        "a.btn:hover,button:hover{background:#0ea5e9}"
        "a.off{background:#dc2626;grid-column:span 2}"
        "input[type=number]{width:100%%;padding:8px;border-radius:6px;border:1px solid #475569;background:#0f172a;color:#fff;box-sizing:border-box;margin:4px 0 10px}"
        "</style></head><body>"
        "<div class='card'><h1>WeMos / NodeMCU Blinker</h1>"
        "<p>Active Mode: <span class='badge'>%s</span></p>"
        "<p style='font-size:.85rem;color:#94a3b8'>Onboard LED: GPIO2 (D4, Active-Low) | FLASH Button: GPIO0 (D3)</p>"
        "<div class='grid'>"
        "<a class='btn' href='/set?mode=slow'>Slow</a>"
        "<a class='btn' href='/set?mode=fast'>Fast</a>"
        "<a class='btn' href='/set?mode=sos'>SOS</a>"
        "<a class='btn' href='/set?mode=slowdown'>Slowdown</a>"
        "<a class='btn' href='/set?mode=speedup'>Speedup</a>"
        "<a class='btn' href='/set?mode=adjustable&on_ms=%lu&off_ms=%lu'>Adjustable</a>"
        "<a class='btn off' href='/set?mode=off'>Turn LED Off</a>"
        "</div></div>"
        "<div class='card'><form action='/set' method='get'>"
        "<input type='hidden' name='mode' value='adjustable'>"
        "<label>Custom ON (ms, 20..60000)</label>"
        "<input type='number' name='on_ms' min='20' max='60000' value='%lu'>"
        "<label>Custom OFF (ms, 20..60000)</label>"
        "<input type='number' name='off_ms' min='20' max='60000' value='%lu'>"
        "<button type='submit' style='width:100%%'>Apply Custom Timing</button>"
        "</form></div></body></html>",
        g_scheduler.mode_label(),
        static_cast<unsigned long>(g_scheduler.custom_on_ms),
        static_cast<unsigned long>(g_scheduler.custom_off_ms),
        static_cast<unsigned long>(g_scheduler.custom_on_ms),
        static_cast<unsigned long>(g_scheduler.custom_off_ms));

    client.write(reinterpret_cast<const uint8_t*>(html), strlen(html));
}

void handle_http_client() {
    WiFiClient client = g_server.available();
    if (!client) {
        return;
    }

    uint32_t wait_start = millis();
    while (!client.available() && (millis() - wait_start < 150)) {
        delay(1);
    }

    if (!client.available()) {
        client.stop();
        return;
    }

    String request_line = client.readStringUntil('\r');
    while (client.available()) {
        client.read();
    }

    if (request_line.indexOf("GET /set?") >= 0) {
        if (request_line.indexOf("mode=slowdown") >= 0) {
            g_scheduler.set_mode(BLINK_MODE_SLOWDOWN);
        } else if (request_line.indexOf("mode=speedup") >= 0) {
            g_scheduler.set_mode(BLINK_MODE_SPEEDUP);
        } else if (request_line.indexOf("mode=slow") >= 0) {
            g_scheduler.set_mode(BLINK_MODE_SLOW);
        } else if (request_line.indexOf("mode=fast") >= 0) {
            g_scheduler.set_mode(BLINK_MODE_FAST);
        } else if (request_line.indexOf("mode=sos") >= 0) {
            g_scheduler.set_mode(BLINK_MODE_SOS);
        } else if (request_line.indexOf("mode=off") >= 0) {
            g_scheduler.set_mode(BLINK_MODE_OFF);
        } else if (request_line.indexOf("mode=adjustable") >= 0) {
            uint32_t on_fallback = parse_query_u32(request_line, "on=", g_scheduler.custom_on_ms, 20, 60000);
            uint32_t off_fallback = parse_query_u32(request_line, "off=", g_scheduler.custom_off_ms, 20, 60000);
            g_scheduler.custom_on_ms = parse_query_u32(request_line, "on_ms=", on_fallback, 20, 60000);
            g_scheduler.custom_off_ms = parse_query_u32(request_line, "off_ms=", off_fallback, 20, 60000);
            g_scheduler.set_mode(BLINK_MODE_ADJUSTABLE);
        }
    }

    send_html_dashboard(client);
    client.stop();
}

void poll_flash_button(uint32_t elapsed_ms) {
    bool raw_pressed = is_flash_button_pressed();
    if (raw_pressed != g_button_raw_pressed) {
        g_button_raw_pressed = raw_pressed;
        g_button_debounce_ms = 0;
        return;
    }
    if (g_button_debounce_ms >= kDebounceWindowMs) {
        return;
    }
    g_button_debounce_ms += elapsed_ms;
    if (g_button_debounce_ms >= kDebounceWindowMs && g_button_stable_pressed != raw_pressed) {
        g_button_stable_pressed = raw_pressed;
        if (g_button_stable_pressed) {
            g_scheduler.cycle_preset();
        }
    }
}

} // namespace

void setup() {
    pinMode(kOnboardLedPin, OUTPUT);
    write_status_led(LED_STATE_OFF);
    pinMode(kFlashButtonPin, INPUT_PULLUP);

    Serial.begin(115200);
    Serial.println();
    Serial.println(F("Starting NodeMCU ESP8266 SoftAP Blinker..."));

    WiFi.mode(WIFI_AP);
    IPAddress ap_ip(192, 168, 4, 1);
    IPAddress gateway(192, 168, 4, 1);
    IPAddress subnet(255, 255, 255, 0);
    WiFi.softAPConfig(ap_ip, gateway, subnet);
    WiFi.softAP(kApSsid);

    g_server.begin();
    g_scheduler.set_mode(BLINK_MODE_SLOW);
    g_last_tick_ms = millis();

    Serial.print(F("SoftAP SSID: "));
    Serial.println(kApSsid);
    Serial.print(F("Web UI URL:  http://"));
    Serial.println(WiFi.softAPIP());
}

void loop() {
    handle_http_client();

    uint32_t now_ms = millis();
    uint32_t elapsed_ms = now_ms - g_last_tick_ms;
    if (elapsed_ms < kTickSliceMs) {
        return;
    }
    g_last_tick_ms = now_ms;

    poll_flash_button(elapsed_ms);

    LedLogicalState desired_led = g_scheduler.tick(elapsed_ms);
    write_status_led(desired_led);
}
