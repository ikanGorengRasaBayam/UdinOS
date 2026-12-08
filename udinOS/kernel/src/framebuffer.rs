// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

use udin_terminal::TextBuffer;
use udin_ubp::FramebufferInfo;

const MAX_COLUMNS: usize = 256;
const MAX_ROWS: usize = 96;
const MAX_HISTORY_LINES: usize = 256;
const BACKGROUND: (u8, u8, u8) = (10, 17, 31);
const FOREGROUND: (u8, u8, u8) = (220, 229, 241);
const HEADER: (u8, u8, u8) = (20, 34, 55);
const ACCENT: (u8, u8, u8) = (48, 210, 190);
const ANSI_COLORS: [(u8, u8, u8); 16] = [
    (0, 0, 0),
    (170, 0, 0),
    (0, 170, 0),
    (170, 85, 0),
    (0, 0, 170),
    (170, 0, 170),
    (0, 170, 170),
    (170, 170, 170),
    (85, 85, 85),
    (255, 85, 85),
    (85, 255, 85),
    (255, 255, 85),
    (85, 85, 255),
    (255, 85, 255),
    (85, 255, 255),
    (255, 255, 255),
];

static mut CONSOLE_BUFFER: TextBuffer<MAX_COLUMNS, MAX_ROWS, MAX_HISTORY_LINES> = TextBuffer::new();
static mut TEXT_CONSOLE: Option<TextConsole> = None;

struct Renderer {
    info: FramebufferInfo,
    virtual_base: u64,
}

impl Renderer {
    fn new(info: FramebufferInfo) -> Result<Self, &'static str> {
        if !info.is_valid() || !info.is_present() {
            return Err("invalid framebuffer metadata");
        }
        let virtual_base = crate::memory::paging::physical_to_virtual(info.base)
            .ok_or("framebuffer base is outside the HHDM")?;
        if virtual_base % core::mem::align_of::<u32>() as u64 != 0
            || virtual_base.checked_add(info.size).is_none()
        {
            return Err("framebuffer range is not safely addressable");
        }
        Ok(Self { info, virtual_base })
    }

    fn fill_rect(
        &self,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        color: (u8, u8, u8),
    ) -> Result<(), &'static str> {
        let Some(pixel) = self.info.encode_rgb(color.0, color.1, color.2) else {
            return Err("unsupported framebuffer pixel format");
        };
        let right = x.saturating_add(width).min(self.info.width);
        let bottom = y.saturating_add(height).min(self.info.height);
        if x >= right || y >= bottom {
            return Ok(());
        }

        for row in y..bottom {
            let row_start = self
                .info
                .pixel_offset(x, row)
                .ok_or("framebuffer row is outside its buffer")?;
            for column in x..right {
                let offset = row_start
                    .checked_add(u64::from(column - x) * 4)
                    .ok_or("framebuffer pixel offset overflow")?;
                let offset_end = offset
                    .checked_add(4)
                    .ok_or("framebuffer pixel offset overflow")?;
                if offset_end > self.info.size {
                    return Err("framebuffer pixel exceeds its buffer");
                }
                let address = self
                    .virtual_base
                    .checked_add(offset)
                    .ok_or("framebuffer virtual address overflow")?;
                let address = usize::try_from(address)
                    .map_err(|_| "framebuffer address does not fit the target")?;
                let destination = address as *mut u32;
                // SAFETY: GOP mapping initialized both aliases as UC, the address
                // is checked against the validated framebuffer size, and callers
                // render during single-core boot before enabling interrupts.
                unsafe { core::ptr::write_volatile(destination, pixel) };
            }
        }
        Ok(())
    }

    fn draw_text(
        &self,
        x: u32,
        y: u32,
        scale: u32,
        text: &str,
        color: (u8, u8, u8),
    ) -> Result<(), &'static str> {
        let character_step = scale
            .checked_mul(6)
            .ok_or("framebuffer text scale overflow")?;
        for (index, character) in text.bytes().enumerate() {
            let index = u32::try_from(index).map_err(|_| "framebuffer text is too long")?;
            let origin_x = x
                .checked_add(
                    index
                        .checked_mul(character_step)
                        .ok_or("framebuffer text position overflow")?,
                )
                .ok_or("framebuffer text position overflow")?;
            self.draw_glyph(origin_x, y, scale, character, color)?;
        }
        Ok(())
    }

    fn draw_glyph(
        &self,
        x: u32,
        y: u32,
        scale: u32,
        character: u8,
        color: (u8, u8, u8),
    ) -> Result<(), &'static str> {
        for (row, bits) in glyph(character).iter().copied().enumerate() {
            let row = u32::try_from(row).map_err(|_| "invalid framebuffer glyph")?;
            for column in 0..5u32 {
                if bits & (1 << (4 - column)) == 0 {
                    continue;
                }
                let origin_y = y
                    .checked_add(
                        row.checked_mul(scale)
                            .ok_or("framebuffer text position overflow")?,
                    )
                    .ok_or("framebuffer text position overflow")?;
                let pixel_x = x
                    .checked_add(
                        column
                            .checked_mul(scale)
                            .ok_or("framebuffer text position overflow")?,
                    )
                    .ok_or("framebuffer text position overflow")?;
                self.fill_rect(pixel_x, origin_y, scale, scale, color)?;
            }
        }
        Ok(())
    }
}

struct TextConsole {
    renderer: Renderer,
    scale: u32,
    body_top: u32,
    cell_width: u32,
    cell_height: u32,
}

impl TextConsole {
    fn new(info: FramebufferInfo) -> Result<(Self, usize, usize), &'static str> {
        let renderer = Renderer::new(info)?;
        let mut scale = if info.width >= 960 && info.height >= 540 {
            2
        } else {
            1
        };
        loop {
            let cell_width = 6 * scale;
            let cell_height = 9 * scale;
            let body_top = 18 * scale;
            let columns = info.width / cell_width;
            let rows = info.height.saturating_sub(body_top) / cell_height;
            if columns != 0
                && rows != 0
                && usize::try_from(columns).is_ok_and(|value| value <= MAX_COLUMNS)
                && usize::try_from(rows).is_ok_and(|value| value <= MAX_ROWS)
            {
                let columns = usize::try_from(columns)
                    .map_err(|_| "framebuffer console width does not fit the target")?;
                let rows = usize::try_from(rows)
                    .map_err(|_| "framebuffer console height does not fit the target")?;
                return Ok((
                    Self {
                        renderer,
                        scale,
                        body_top,
                        cell_width,
                        cell_height,
                    },
                    columns,
                    rows,
                ));
            }
            if scale == 8 {
                return Err("framebuffer dimensions exceed text console limits");
            }
            scale += 1;
        }
    }

    fn render_all(
        &self,
        buffer: &TextBuffer<MAX_COLUMNS, MAX_ROWS, MAX_HISTORY_LINES>,
    ) -> Result<(), &'static str> {
        self.draw_header(buffer.is_scrolled_back())?;
        self.draw_body(buffer)
    }

    fn draw_header(&self, scrolled_back: bool) -> Result<(), &'static str> {
        self.renderer
            .fill_rect(0, 0, self.renderer.info.width, self.body_top, HEADER)?;
        self.renderer.draw_text(
            3 * self.scale,
            3 * self.scale,
            self.scale,
            if scrolled_back {
                "UDIN OS / SCROLLBACK VIEW"
            } else {
                "UDIN OS / FRAMEBUFFER CONSOLE"
            },
            FOREGROUND,
        )?;
        self.renderer.fill_rect(
            0,
            self.body_top - self.scale,
            self.renderer.info.width,
            self.scale,
            ACCENT,
        )
    }

    fn draw_body(
        &self,
        buffer: &TextBuffer<MAX_COLUMNS, MAX_ROWS, MAX_HISTORY_LINES>,
    ) -> Result<(), &'static str> {
        let body_height = self.renderer.info.height.saturating_sub(self.body_top);
        self.renderer.fill_rect(
            0,
            self.body_top,
            self.renderer.info.width,
            body_height,
            BACKGROUND,
        )?;
        for row in 0..buffer.rows() {
            self.draw_row(buffer, row)?;
        }
        Ok(())
    }

    fn draw_row(
        &self,
        buffer: &TextBuffer<MAX_COLUMNS, MAX_ROWS, MAX_HISTORY_LINES>,
        row: usize,
    ) -> Result<(), &'static str> {
        if row >= buffer.rows() {
            return Err("framebuffer console row is out of bounds");
        }
        let row = u32::try_from(row).map_err(|_| "framebuffer console row is too large")?;
        let origin_y = self
            .body_top
            .checked_add(
                row.checked_mul(self.cell_height)
                    .ok_or("framebuffer console row offset overflow")?,
            )
            .ok_or("framebuffer console row offset overflow")?;
        self.renderer.fill_rect(
            0,
            origin_y,
            self.renderer.info.width,
            self.cell_height,
            BACKGROUND,
        )?;

        for column in 0..buffer.columns() {
            let character = buffer
                .cell(column, row as usize)
                .ok_or("framebuffer console cell is out of bounds")?;
            let style = buffer
                .cell_style(column, row as usize)
                .ok_or("framebuffer console style is out of bounds")?;
            let column =
                u32::try_from(column).map_err(|_| "framebuffer console column is too large")?;
            let origin_x = column
                .checked_mul(self.cell_width)
                .ok_or("framebuffer console column offset overflow")?;
            if let Some(background) = style.background {
                self.renderer.fill_rect(
                    origin_x,
                    origin_y,
                    self.cell_width,
                    self.cell_height,
                    ansi_color(background)?,
                )?;
            }
            let foreground = match style.foreground {
                Some(color) if style.bold && color < 8 => ansi_color(color + 8)?,
                Some(color) => ansi_color(color)?,
                None => FOREGROUND,
            };
            self.renderer
                .draw_glyph(origin_x, origin_y, self.scale, character, foreground)?;
        }

        if let Some((cursor_column, cursor_row)) = buffer.cursor() {
            if cursor_row != row as usize {
                return Ok(());
            }
            let cursor_column = u32::try_from(cursor_column)
                .map_err(|_| "framebuffer console cursor is too large")?;
            let origin_x = cursor_column
                .checked_mul(self.cell_width)
                .ok_or("framebuffer console cursor offset overflow")?;
            let origin_y = origin_y
                .checked_add(7 * self.scale)
                .ok_or("framebuffer console cursor offset overflow")?;
            self.renderer
                .fill_rect(origin_x, origin_y, 5 * self.scale, self.scale, ACCENT)?;
        }
        Ok(())
    }
}

/// Initializes the text console over the mapped GOP framebuffer.
///
/// # Safety
/// The caller must ensure the complete framebuffer range is mapped UC in the
/// HHDM and that interrupts are disabled so no concurrent access can occur.
pub(crate) unsafe fn initialize_text_console(info: FramebufferInfo) -> Result<(), &'static str> {
    let (console, columns, rows) = TextConsole::new(info)?;
    // SAFETY: The caller guarantees single-core initialization with interrupts disabled.
    let buffer = unsafe { &mut *core::ptr::addr_of_mut!(CONSOLE_BUFFER) };
    if !buffer.resize(columns, rows) {
        return Err("framebuffer text console dimensions exceed its buffer");
    }
    buffer.write_str("\x1b[32mUdin OS console ready.\x1b[0m\n> ");
    console.render_all(buffer)?;
    // SAFETY: The caller guarantees single-core initialization with interrupts disabled.
    unsafe {
        core::ptr::addr_of_mut!(TEXT_CONSOLE).write(Some(console));
    }
    Ok(())
}

/// Echoes one translated keyboard byte to the active framebuffer console.
///
/// # Safety
/// The caller must disable interrupts and ensure this is the only console
/// consumer.
pub(crate) unsafe fn write_console_byte(byte: u8) -> Result<(), &'static str> {
    // SAFETY: The caller guarantees exclusive access while interrupts are disabled.
    let buffer = unsafe { &mut *core::ptr::addr_of_mut!(CONSOLE_BUFFER) };
    // SAFETY: The caller guarantees exclusive access while interrupts are disabled.
    let console_slot = unsafe { &mut *core::ptr::addr_of_mut!(TEXT_CONSOLE) };
    let Some(console) = console_slot.as_mut() else {
        return Err("framebuffer text console is not initialized");
    };

    let old_cursor = buffer.cursor();
    let redraw_all = buffer.write_byte(byte);
    let new_cursor = buffer.cursor();
    let result = if redraw_all {
        console.render_all(buffer)
    } else if let (Some((_, old_row)), Some((_, new_row))) = (old_cursor, new_cursor) {
        console.draw_row(buffer, old_row).and_then(|()| {
            if new_row == old_row {
                Ok(())
            } else {
                console.draw_row(buffer, new_row)
            }
        })
    } else {
        console.render_all(buffer)
    };
    if result.is_err() {
        *console_slot = None;
    }
    result
}

/// Clears the visible console and its scrollback history.
///
/// # Safety
/// The caller must disable interrupts and ensure this is the only console
/// consumer.
pub(crate) unsafe fn clear_console() -> Result<(), &'static str> {
    // SAFETY: The caller guarantees exclusive access while interrupts are disabled.
    let buffer = unsafe { &mut *core::ptr::addr_of_mut!(CONSOLE_BUFFER) };
    // SAFETY: The caller guarantees exclusive access while interrupts are disabled.
    let console_slot = unsafe { &mut *core::ptr::addr_of_mut!(TEXT_CONSOLE) };
    let Some(console) = console_slot.as_mut() else {
        return Err("framebuffer text console is not initialized");
    };

    buffer.clear();
    let result = console.render_all(buffer);
    if result.is_err() {
        *console_slot = None;
    }
    result
}

/// Moves the framebuffer console by approximately half a page.
///
/// # Safety
/// The caller must disable interrupts and ensure this is the only console
/// consumer.
pub(crate) unsafe fn scroll_console(up: bool) -> Result<(), &'static str> {
    // SAFETY: The caller guarantees exclusive access while interrupts are disabled.
    let buffer = unsafe { &mut *core::ptr::addr_of_mut!(CONSOLE_BUFFER) };
    // SAFETY: The caller guarantees exclusive access while interrupts are disabled.
    let console_slot = unsafe { &mut *core::ptr::addr_of_mut!(TEXT_CONSOLE) };
    let Some(console) = console_slot.as_mut() else {
        return Err("framebuffer text console is not initialized");
    };

    let amount = (buffer.rows() / 2).max(1);
    let changed = if up {
        buffer.scroll_up(amount)
    } else {
        buffer.scroll_down(amount)
    };
    if !changed {
        return Ok(());
    }

    let result = console.render_all(buffer);
    if result.is_err() {
        *console_slot = None;
    }
    result
}

/// Draws a static startup splash through the already-configured HHDM alias.
///
/// # Safety
/// The caller must ensure the full framebuffer range is mapped UC in the HHDM
/// and that no other CPU or interrupt handler accesses it concurrently.
pub(crate) unsafe fn render_boot_splash(info: FramebufferInfo) -> Result<(), &'static str> {
    let renderer = Renderer::new(info)?;
    let scale = (info.width / 160).min(info.height / 100).clamp(1, 8);
    let subtitle_scale = (scale / 2).max(1);
    let margin = (info.width / 12).min(96);
    let title_y = info.height / 5;
    let title_text_y = title_y.saturating_add(scale.saturating_mul(5));
    let subtitle_y = title_y.saturating_add(scale.saturating_mul(14));
    let status_y = subtitle_y.saturating_add(subtitle_scale.saturating_mul(9));
    let bar_y = status_y.saturating_add(subtitle_scale.saturating_mul(10));

    renderer.fill_rect(0, 0, info.width, info.height, (10, 17, 31))?;
    renderer.fill_rect(0, 0, info.width, 8, (48, 210, 190))?;
    renderer.fill_rect(margin, title_y, scale * 3, scale * 3, (48, 210, 190))?;
    renderer.fill_rect(
        margin + scale * 3,
        title_y,
        scale * 3,
        scale * 3,
        (65, 130, 240),
    )?;
    renderer.draw_text(margin, title_text_y, scale, "UDIN OS", (236, 242, 250))?;
    renderer.draw_text(
        margin,
        subtitle_y,
        subtitle_scale,
        "GRAPHICS READY",
        (48, 210, 190),
    )?;
    renderer.draw_text(
        margin,
        status_y,
        subtitle_scale,
        "GOP MODE ACTIVE",
        (170, 185, 205),
    )?;

    let bar_width = info.width.saturating_sub(margin.saturating_mul(2));
    let first_segment = bar_width / 3;
    let second_segment = bar_width / 3;
    renderer.fill_rect(margin, bar_y, first_segment, 8, (48, 210, 190))?;
    renderer.fill_rect(
        margin.saturating_add(first_segment),
        bar_y,
        second_segment,
        8,
        (65, 130, 240),
    )?;
    renderer.fill_rect(
        margin
            .saturating_add(first_segment)
            .saturating_add(second_segment),
        bar_y,
        bar_width.saturating_sub(first_segment.saturating_add(second_segment)),
        8,
        (105, 120, 150),
    )?;
    Ok(())
}

fn ansi_color(index: u8) -> Result<(u8, u8, u8), &'static str> {
    ANSI_COLORS
        .get(usize::from(index))
        .copied()
        .ok_or("terminal ANSI color index is out of bounds")
}

fn glyph(character: u8) -> [u8; 7] {
    const UPPER: [[u8; 7]; 26] = [
        [14, 17, 17, 31, 17, 17, 17],
        [30, 17, 17, 30, 17, 17, 30],
        [14, 17, 16, 16, 16, 17, 14],
        [30, 17, 17, 17, 17, 17, 30],
        [31, 16, 16, 30, 16, 16, 31],
        [31, 16, 16, 30, 16, 16, 16],
        [14, 17, 16, 23, 17, 17, 15],
        [17, 17, 17, 31, 17, 17, 17],
        [14, 4, 4, 4, 4, 4, 14],
        [7, 2, 2, 2, 2, 18, 12],
        [17, 18, 20, 24, 20, 18, 17],
        [16, 16, 16, 16, 16, 16, 31],
        [17, 27, 21, 21, 17, 17, 17],
        [17, 25, 21, 19, 17, 17, 17],
        [14, 17, 17, 17, 17, 17, 14],
        [30, 17, 17, 30, 16, 16, 16],
        [14, 17, 17, 17, 21, 18, 13],
        [30, 17, 17, 30, 20, 18, 17],
        [15, 16, 16, 14, 1, 1, 30],
        [31, 4, 4, 4, 4, 4, 4],
        [17, 17, 17, 17, 17, 17, 14],
        [17, 17, 17, 17, 17, 10, 4],
        [17, 17, 17, 21, 21, 21, 10],
        [17, 17, 10, 4, 10, 17, 17],
        [17, 17, 10, 4, 4, 4, 4],
        [31, 1, 2, 4, 8, 16, 31],
    ];
    const DIGITS: [[u8; 7]; 10] = [
        [14, 17, 19, 21, 25, 17, 14],
        [4, 12, 4, 4, 4, 4, 14],
        [14, 17, 1, 2, 4, 8, 31],
        [30, 1, 1, 14, 1, 1, 30],
        [2, 6, 10, 18, 31, 2, 2],
        [31, 16, 16, 30, 1, 1, 30],
        [14, 16, 16, 30, 17, 17, 14],
        [31, 1, 2, 4, 8, 8, 8],
        [14, 17, 17, 14, 17, 17, 14],
        [14, 17, 17, 15, 1, 1, 14],
    ];
    const LOWER: [[u8; 7]; 26] = [
        [0, 0, 14, 1, 15, 17, 15],
        [16, 16, 30, 17, 17, 17, 30],
        [0, 0, 14, 16, 16, 17, 14],
        [1, 1, 15, 17, 17, 17, 15],
        [0, 0, 14, 17, 31, 16, 14],
        [6, 9, 8, 28, 8, 8, 8],
        [0, 0, 15, 17, 17, 15, 1],
        [16, 16, 30, 17, 17, 17, 17],
        [4, 0, 12, 4, 4, 4, 14],
        [2, 0, 6, 2, 2, 18, 12],
        [16, 16, 18, 20, 24, 20, 18],
        [12, 4, 4, 4, 4, 4, 14],
        [0, 0, 26, 21, 21, 21, 21],
        [0, 0, 30, 17, 17, 17, 17],
        [0, 0, 14, 17, 17, 17, 14],
        [0, 0, 30, 17, 17, 30, 16],
        [0, 0, 15, 17, 17, 15, 1],
        [0, 0, 22, 25, 16, 16, 16],
        [0, 0, 15, 16, 14, 1, 30],
        [8, 8, 28, 8, 8, 9, 6],
        [0, 0, 17, 17, 17, 19, 13],
        [0, 0, 17, 17, 17, 10, 4],
        [0, 0, 17, 17, 21, 21, 10],
        [0, 0, 17, 10, 4, 10, 17],
        [0, 0, 17, 17, 17, 15, 1],
        [0, 0, 31, 2, 4, 8, 31],
    ];

    match character {
        b'A'..=b'Z' => UPPER[usize::from(character - b'A')],
        b'a'..=b'z' => LOWER[usize::from(character - b'a')],
        b'0'..=b'9' => DIGITS[usize::from(character - b'0')],
        b' ' => [0; 7],
        b'!' => [4, 4, 4, 4, 4, 0, 4],
        b'"' => [10, 10, 10, 0, 0, 0, 0],
        b'#' => [10, 31, 10, 10, 31, 10, 0],
        b'$' => [4, 15, 20, 14, 5, 30, 4],
        b'%' => [17, 2, 4, 8, 16, 17, 0],
        b'&' => [12, 18, 20, 8, 21, 18, 13],
        b'\'' => [4, 4, 2, 0, 0, 0, 0],
        b'(' => [2, 4, 8, 8, 8, 4, 2],
        b')' => [8, 4, 2, 2, 2, 4, 8],
        b'*' => [0, 21, 14, 31, 14, 21, 0],
        b'+' => [0, 4, 4, 31, 4, 4, 0],
        b',' => [0, 0, 0, 0, 4, 4, 8],
        b'-' => [0, 0, 0, 31, 0, 0, 0],
        b'.' => [0, 0, 0, 0, 0, 12, 12],
        b'/' => [1, 2, 4, 8, 16, 0, 0],
        b':' => [0, 12, 12, 0, 12, 12, 0],
        b';' => [0, 12, 12, 0, 4, 4, 8],
        b'<' => [2, 4, 8, 16, 8, 4, 2],
        b'=' => [0, 31, 0, 31, 0, 0, 0],
        b'>' => [8, 4, 2, 1, 2, 4, 8],
        b'?' => [14, 17, 1, 2, 4, 0, 4],
        b'@' => [14, 17, 1, 13, 21, 21, 14],
        b'[' => [14, 8, 8, 8, 8, 8, 14],
        b'\\' => [16, 8, 4, 2, 1, 0, 0],
        b']' => [14, 2, 2, 2, 2, 2, 14],
        b'^' => [4, 10, 17, 0, 0, 0, 0],
        b'_' => [0, 0, 0, 0, 0, 0, 31],
        b'`' => [8, 4, 2, 0, 0, 0, 0],
        b'{' => [2, 4, 4, 8, 4, 4, 2],
        b'|' => [4, 4, 4, 4, 4, 4, 4],
        b'}' => [8, 4, 4, 2, 4, 4, 8],
        b'~' => [0, 0, 9, 22, 0, 0, 0],
        _ => [14, 17, 1, 2, 4, 0, 4],
    }
}
