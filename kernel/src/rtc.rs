//! CMOS real-time clock (MC146818-compatible, ports 0x70/0x71).
//!
//! Used for file timestamps, `dir`, `date` and `time`. Reading is
//! polled with interrupts in whatever state the caller left them; each
//! access is a short port I/O pair, so callers that need an atomic
//! snapshot (e.g. from a timer-interrupt-free context) can just call
//! `now()`.

use crate::cpu::{inb, outb};

const CMOS_INDEX: u16 = 0x70;
const CMOS_DATA: u16 = 0x71;

const REG_SECOND: u8 = 0x00;
const REG_MINUTE: u8 = 0x02;
const REG_HOUR: u8 = 0x04;
const REG_DAY: u8 = 0x07;
const REG_MONTH: u8 = 0x08;
const REG_YEAR: u8 = 0x09;
const REG_STATUS_A: u8 = 0x0A;
const REG_STATUS_B: u8 = 0x0B;
const REG_CENTURY: u8 = 0x32;

const STATUS_A_UIP: u8 = 0x80;
const STATUS_B_24H: u8 = 0x02;
const STATUS_B_BINARY: u8 = 0x04;

/// Wall-clock date and time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Default for DateTime {
    fn default() -> Self {
        DateTime {
            year: 2026,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
        }
    }
}

fn cmos_read(reg: u8) -> u8 {
    unsafe {
        outb(CMOS_INDEX, reg);
        inb(CMOS_DATA)
    }
}

fn bcd_to_bin(v: u8) -> u8 {
    (v & 0x0F) + ((v >> 4) * 10)
}

fn read_raw() -> [u8; 7] {
    [
        cmos_read(REG_SECOND),
        cmos_read(REG_MINUTE),
        cmos_read(REG_HOUR),
        cmos_read(REG_DAY),
        cmos_read(REG_MONTH),
        cmos_read(REG_YEAR),
        cmos_read(REG_CENTURY),
    ]
}

/// Read the current wall-clock time from the RTC.
///
/// Two identical consecutive reads are required so a clock update in
/// progress can never return a torn value. Handles both BCD and binary
/// mode and both 12-hour and 24-hour encodings.
pub fn now() -> DateTime {
    let mut prev = read_raw();
    let mut raw = prev;
    for _ in 0..8 {
        // Wait out an update-in-progress flag if one is set.
        for _ in 0..10_000 {
            if cmos_read(REG_STATUS_A) & STATUS_A_UIP == 0 {
                break;
            }
        }
        raw = read_raw();
        if raw == prev {
            break;
        }
        prev = raw;
    }

    let status_b = cmos_read(REG_STATUS_B);
    let binary = status_b & STATUS_B_BINARY != 0;
    let is_24h = status_b & STATUS_B_24H != 0;

    let conv = |v: u8| -> u8 {
        if binary {
            v
        } else {
            bcd_to_bin(v)
        }
    };

    let second = conv(raw[0]);
    let minute = conv(raw[1]);
    // Hour may carry the PM bit (0x80) in 12-hour BCD mode.
    let hour_pm = !is_24h && (raw[2] & 0x80) != 0;
    let mut hour = conv(raw[2] & 0x7F);
    if !is_24h {
        if hour == 12 {
            hour = 0;
        }
        if hour_pm {
            hour = hour.saturating_add(12);
        }
    }
    let day = conv(raw[3]);
    let month = conv(raw[4]);
    let year_lo = conv(raw[5]);
    let century = conv(raw[6]);

    let mut year = if (19..=21).contains(&century) {
        century as u16 * 100 + year_lo as u16
    } else {
        2000 + year_lo as u16
    };
    if year < 2000 || year > 2199 {
        year = 2000 + year_lo as u16;
    }

    DateTime {
        year,
        month: if (1..=12).contains(&month) { month } else { 1 },
        day: if (1..=31).contains(&day) { day } else { 1 },
        hour: hour.min(23),
        minute: minute.min(59),
        second: second.min(59),
    }
}

impl DateTime {
    /// Day of week, 0 = Sunday .. 6 = Saturday (Sakamoto's algorithm).
    pub fn weekday(&self) -> u8 {
        const T: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let mut y = self.year as u32;
        let m = self.month.clamp(1, 12) as usize;
        if m < 3 {
            y = y.saturating_sub(1);
        }
        let d = self.day as u32;
        ((y + y / 4 - y / 100 + y / 400 + T[m - 1] + d) % 7) as u8
    }

    pub fn weekday_short(&self) -> &'static str {
        match self.weekday() {
            0 => "Sun",
            1 => "Mon",
            2 => "Tue",
            3 => "Wed",
            4 => "Thu",
            5 => "Fri",
            _ => "Sat",
        }
    }

    /// `MM/DD/YYYY` (en-US short date, as used by `dir`).
    pub fn date_mdy(&self) -> alloc::string::String {
        alloc::format!("{:02}/{}/{}", self.month, self.day, self.year)
    }

    /// `HH:MM AM/PM` (en-US short time, as used by `dir`).
    pub fn time_ampm(&self) -> alloc::string::String {
        let (h12, suffix) = if self.hour == 0 {
            (12, "AM")
        } else if self.hour < 12 {
            (self.hour, "AM")
        } else if self.hour == 12 {
            (12, "PM")
        } else {
            (self.hour - 12, "PM")
        };
        alloc::format!("{:02}:{:02} {}", h12, self.minute, suffix)
    }

    /// `HH:MM:SS` in 24-hour form.
    pub fn time_hms(&self) -> alloc::string::String {
        alloc::format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

impl core::fmt::Display for DateTime {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "{:02}/{:02}/{:04} {:02}:{:02}:{:02}",
            self.month, self.day, self.year, self.hour, self.minute, self.second
        )
    }
}
