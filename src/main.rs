#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod memory;

use std::ffi::c_void;
use std::mem::zeroed;
use std::ptr::{null, null_mut};

use memory::{CleanMode, MemoryStats, clean_memory, query_memory_stats};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, FW_BOLD, FW_MEDIUM, FW_NORMAL, GetStockObject, InvalidateRect,
    NULL_BRUSH, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TRACKMOUSEEVENT, TME_LEAVE, TrackMouseEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW,
    DrawIconEx, GetClientRect, GetMessageW, GetSystemMetrics, HTCAPTION, HTCLIENT,
    IDC_ARROW, LoadCursorW, LoadImageW, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, MSG,
    PostQuitMessage, RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN, SW_MINIMIZE, SW_SHOW,
    SetTimer, ShowWindow, TranslateMessage, WM_CREATE, WM_DESTROY, WM_ERASEBKGND,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT, WM_TIMER,
    WNDCLASSEXW, WS_POPUP, WS_VISIBLE,
};

// Window & layout constants (logical 1x px matching the GPUI design)
const WIN_W: i32 = 270;
const WIN_H: i32 = 350;
const TITLEBAR_H: i32 = 32;
const TIMER_ID: usize = 1;

// Colors (ARGB for GDI+)
const C_BG_WINDOW: u32 = 0xFF121316;
const C_BG_CARD: u32 = 0xFF1D1E22;
const C_BG_PILL: u32 = 0xFF222327;
const C_BG_MENU: u32 = 0xFF1D1E22;
const C_BG_HOVER: u32 = 0xFF2A2B31;
const C_BORDER_CARD: u32 = 0xFF35363C;
const C_BORDER_PILL: u32 = 0xFF6E321A;
const C_TRACK_RING: u32 = 0xFF2B2C30;
const C_ACCENT_RUST: u32 = 0xFFF05A28;

// Colors (BGR COLORREF for GDI text)
const T_PRIMARY: COLORREF = 0x00F5F2F0;
const T_SECONDARY: COLORREF = 0x00D1CBC9;
const T_MUTED: COLORREF = 0x00A39C9A;
const T_RUST: COLORREF = 0x00285AF0;
const T_OK: COLORREF = 0x006ACE9E;
const T_WARN: COLORREF = 0x0068AFE0;

// GDI+ Flat API bindings
#[repr(C)]
struct GdiplusStartupInput {
    gdiplus_version: u32,
    debug_event_callback: *mut c_void,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[link(name = "gdiplus")]
unsafe extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateFromHDC(hdc: *mut c_void, graphics: *mut *mut c_void) -> i32;
    fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
    fn GdipSetSmoothingMode(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipGraphicsClear(graphics: *mut c_void, color: u32) -> i32;
    fn GdipCreateSolidFill(color: u32, brush: *mut *mut c_void) -> i32;
    fn GdipDeleteBrush(brush: *mut c_void) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut *mut c_void) -> i32;
    fn GdipDeletePen(pen: *mut c_void) -> i32;
    fn GdipDrawArc(
        graphics: *mut c_void,
        pen: *mut c_void,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        start_angle: f32,
        sweep_angle: f32,
    ) -> i32;
    fn GdipFillEllipse(graphics: *mut c_void, brush: *mut c_void, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipDrawEllipse(graphics: *mut c_void, pen: *mut c_void, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipCreatePath(fill_mode: i32, path: *mut *mut c_void) -> i32;
    fn GdipDeletePath(path: *mut c_void) -> i32;
    fn GdipAddPathArc(path: *mut c_void, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipClosePathFigure(path: *mut c_void) -> i32;
    fn GdipFillPath(graphics: *mut c_void, brush: *mut c_void, path: *mut c_void) -> i32;
    fn GdipDrawPath(graphics: *mut c_void, pen: *mut c_void, path: *mut c_void) -> i32;
    fn GdipFillRectangle(graphics: *mut c_void, brush: *mut c_void, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipDrawLine(graphics: *mut c_void, pen: *mut c_void, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
}

const SMOOTHING_MODE_ANTI_ALIAS: i32 = 4;
const UNIT_PIXEL: i32 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    None,
    Min,
    Close,
    ClearBtn,
    DropBtn,
    MenuRam,
    MenuRamCache,
}

struct AppState {
    stats: MemoryStats,
    selected_mode: CleanMode,
    menu_open: bool,
    hover: Hit,
    status: Option<(String, bool)>,
    status_ticks: u32,
    icon: *mut c_void,
    tracking_mouse: bool,
}

static mut STATE: Option<AppState> = None;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn rect_contains(r: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    x >= r.0 && x < r.2 && y >= r.1 && y < r.3
}

// Button hit boxes (left, top, right, bottom)
const R_MIN: (i32, i32, i32, i32) = (WIN_W - 76, 0, WIN_W - 38, TITLEBAR_H);
const R_CLOSE: (i32, i32, i32, i32) = (WIN_W - 38, 0, WIN_W, TITLEBAR_H);
const R_PILL_CLEAR: (i32, i32, i32, i32) = (82, 168, 152, 200);
const R_PILL_DROP: (i32, i32, i32, i32) = (153, 168, 188, 200);
const R_MENU: (i32, i32, i32, i32) = (61, 206, 209, 266);
const R_MENU_RAM: (i32, i32, i32, i32) = (65, 210, 205, 236);
const R_MENU_RAM_CACHE: (i32, i32, i32, i32) = (65, 236, 205, 262);

fn hit_test(x: i32, y: i32, menu_open: bool) -> Hit {
    if menu_open {
        if rect_contains(R_MENU_RAM, x, y) {
            return Hit::MenuRam;
        }
        if rect_contains(R_MENU_RAM_CACHE, x, y) {
            return Hit::MenuRamCache;
        }
    }
    if rect_contains(R_MIN, x, y) {
        Hit::Min
    } else if rect_contains(R_CLOSE, x, y) {
        Hit::Close
    } else if rect_contains(R_PILL_CLEAR, x, y) {
        Hit::ClearBtn
    } else if rect_contains(R_PILL_DROP, x, y) {
        Hit::DropBtn
    } else {
        Hit::None
    }
}

unsafe fn round_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut c_void {
    let mut path: *mut c_void = null_mut();
    unsafe {
        GdipCreatePath(0, &mut path);
        let d = r * 2.0;
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
    }
    path
}

unsafe fn fill_round_rect(g: *mut c_void, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
    unsafe {
        let p = round_rect_path(x, y, w, h, r);
        let mut brush: *mut c_void = null_mut();
        GdipCreateSolidFill(color, &mut brush);
        GdipFillPath(g, brush, p);
        GdipDeleteBrush(brush);
        GdipDeletePath(p);
    }
}

unsafe fn stroke_round_rect(g: *mut c_void, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32, width: f32) {
    unsafe {
        let p = round_rect_path(x, y, w, h, r);
        let mut pen: *mut c_void = null_mut();
        GdipCreatePen1(color, width, UNIT_PIXEL, &mut pen);
        GdipDrawPath(g, pen, p);
        GdipDeletePen(pen);
        GdipDeletePath(p);
    }
}

unsafe fn draw_text_gdi(
    hdc: *mut c_void,
    text: &str,
    r: RECT,
    color: COLORREF,
    flags: u32,
) {
    unsafe {
        SetTextColor(hdc, color);
        let w = wide(text);
        let mut rr = r;
        DrawTextW(hdc, w.as_ptr(), -1, &mut rr, flags);
    }
}

unsafe fn make_font(height: i32, weight: i32) -> *mut c_void {
    unsafe {
        let face = wide("Segoe UI");
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            0,
            0,
            0,
            5, // CLEARTYPE_QUALITY
            0,
            face.as_ptr(),
        )
    }
}

unsafe fn paint(hwnd: HWND, state: &AppState) {
    unsafe {
        let mut ps: PAINTSTRUCT = zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);

        let mut rc: RECT = zeroed();
        GetClientRect(hwnd, &mut rc);
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;

        let mem_dc = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old_bmp = SelectObject(mem_dc, bmp);

        let mut g: *mut c_void = null_mut();
        GdipCreateFromHDC(mem_dc, &mut g);
        GdipSetSmoothingMode(g, SMOOTHING_MODE_ANTI_ALIAS);
        GdipGraphicsClear(g, C_BG_WINDOW);

        // Titlebar button hovers
        if state.hover == Hit::Min {
            let mut b: *mut c_void = null_mut();
            GdipCreateSolidFill(C_BG_HOVER, &mut b);
            GdipFillRectangle(g, b, R_MIN.0 as f32, R_MIN.1 as f32, (R_MIN.2 - R_MIN.0) as f32, TITLEBAR_H as f32);
            GdipDeleteBrush(b);
        }
        if state.hover == Hit::Close {
            let mut b: *mut c_void = null_mut();
            GdipCreateSolidFill(C_ACCENT_RUST, &mut b);
            GdipFillRectangle(g, b, R_CLOSE.0 as f32, R_CLOSE.1 as f32, (R_CLOSE.2 - R_CLOSE.0) as f32, TITLEBAR_H as f32);
            GdipDeleteBrush(b);
        }

        // Circular RAM progress ring
        let ring_x = 81.0_f32;
        let ring_y = 46.0_f32;
        let ring_d = 108.0_f32;
        let mut track_pen: *mut c_void = null_mut();
        GdipCreatePen1(C_TRACK_RING, 6.0, UNIT_PIXEL, &mut track_pen);
        GdipDrawEllipse(g, track_pen, ring_x, ring_y, ring_d, ring_d);
        GdipDeletePen(track_pen);

        let pct = state.stats.load_pct.min(100);
        if pct > 0 {
            let mut arc_pen: *mut c_void = null_mut();
            GdipCreatePen1(C_ACCENT_RUST, 6.0, UNIT_PIXEL, &mut arc_pen);
            let sweep = (pct as f32 / 100.0) * 360.0;
            GdipDrawArc(g, arc_pen, ring_x, ring_y, ring_d, ring_d, -90.0, sweep);
            GdipDeletePen(arc_pen);
        }

        // Pill button: Clear | ▾
        fill_round_rect(g, 82.0, 168.0, 106.0, 32.0, 16.0, C_BG_PILL);
        if state.hover == Hit::ClearBtn {
            let mut p: *mut c_void = null_mut();
            GdipCreatePath(0, &mut p);
            GdipAddPathArc(p, 82.0, 168.0, 32.0, 32.0, 90.0, 180.0);
            GdipClosePathFigure(p);
            let mut b: *mut c_void = null_mut();
            GdipCreateSolidFill(C_BG_HOVER, &mut b);
            GdipFillPath(g, b, p);
            GdipFillRectangle(g, b, 98.0, 168.0, 54.0, 32.0);
            GdipDeleteBrush(b);
            GdipDeletePath(p);
        } else if state.hover == Hit::DropBtn {
            let mut p: *mut c_void = null_mut();
            GdipCreatePath(0, &mut p);
            GdipAddPathArc(p, 156.0, 168.0, 32.0, 32.0, 270.0, 180.0);
            GdipClosePathFigure(p);
            let mut b: *mut c_void = null_mut();
            GdipCreateSolidFill(C_BG_HOVER, &mut b);
            GdipFillPath(g, b, p);
            GdipFillRectangle(g, b, 153.0, 168.0, 19.0, 32.0);
            GdipDeleteBrush(b);
            GdipDeletePath(p);
        }
        stroke_round_rect(g, 82.0, 168.0, 106.0, 32.0, 16.0, C_BORDER_PILL, 1.0);
        let mut div_pen: *mut c_void = null_mut();
        GdipCreatePen1(C_BORDER_PILL, 1.0, UNIT_PIXEL, &mut div_pen);
        GdipDrawLine(g, div_pen, 152.0, 175.0, 152.0, 193.0);
        GdipDeletePen(div_pen);

        // Info cards
        fill_round_rect(g, 16.0, 224.0, 238.0, 50.0, 12.0, C_BG_CARD);
        stroke_round_rect(g, 16.0, 224.0, 238.0, 50.0, 12.0, C_BORDER_CARD, 1.0);

        fill_round_rect(g, 16.0, 282.0, 238.0, 50.0, 12.0, C_BG_CARD);
        stroke_round_rect(g, 16.0, 282.0, 238.0, 50.0, 12.0, C_BORDER_CARD, 1.0);

        GdipDeleteGraphics(g);

        // Draw titlebar icon
        if !state.icon.is_null() {
            DrawIconEx(mem_dc, 12, 7, state.icon, 18, 18, 0, null_mut(), 0x0003);
        }

        // GDI Text pass
        SetBkMode(mem_dc, TRANSPARENT as i32);
        SelectObject(mem_dc, GetStockObject(NULL_BRUSH));

        let f_title = make_font(-12, FW_MEDIUM as i32);
        let f_pct = make_font(-24, FW_BOLD as i32);
        let f_btn = make_font(-13, FW_NORMAL as i32);
        let f_small = make_font(-12, FW_NORMAL as i32);
        let f_old = SelectObject(mem_dc, f_title);

        // Title & window controls
        draw_text_gdi(mem_dc, "RS Ram Cleaner", RECT { left: 36, top: 0, right: 190, bottom: TITLEBAR_H }, T_PRIMARY, 0x24); // VCENTER | SINGLELINE
        SelectObject(mem_dc, f_btn);
        draw_text_gdi(mem_dc, "─", RECT { left: R_MIN.0, top: 0, right: R_MIN.2, bottom: TITLEBAR_H }, T_SECONDARY, 0x25);
        draw_text_gdi(
            mem_dc,
            "✕",
            RECT { left: R_CLOSE.0, top: 0, right: R_CLOSE.2, bottom: TITLEBAR_H },
            if state.hover == Hit::Close { T_PRIMARY } else { T_SECONDARY },
            0x25,
        );

        // Ring percentage
        SelectObject(mem_dc, f_pct);
        draw_text_gdi(
            mem_dc,
            &format!("{pct}%"),
            RECT { left: 81, top: 46, right: 189, bottom: 154 },
            T_PRIMARY,
            0x25,
        );

        // Pill text
        SelectObject(mem_dc, f_btn);
        draw_text_gdi(mem_dc, "Clear", RECT { left: 86, top: 168, right: 152, bottom: 200 }, T_PRIMARY, 0x25);
        draw_text_gdi(mem_dc, "▾", RECT { left: 152, top: 168, right: 186, bottom: 200 }, T_SECONDARY, 0x25);

        // Status text (fixed slot between pill & cards)
        SelectObject(mem_dc, f_small);
        if let Some((msg, is_err)) = &state.status {
            draw_text_gdi(
                mem_dc,
                msg,
                RECT { left: 16, top: 203, right: 254, bottom: 221 },
                if *is_err { T_WARN } else { T_OK },
                0x25,
            );
        }

        // Physical memory card text
        let phys_usage = format!(
            "{} / {} GB ",
            MemoryStats::format_gb(state.stats.used_phys()),
            MemoryStats::format_gb(state.stats.total_phys)
        );
        draw_text_gdi(mem_dc, "Physical memory", RECT { left: 30, top: 232, right: 240, bottom: 248 }, T_MUTED, 0x20);
        draw_text_gdi(mem_dc, &phys_usage, RECT { left: 30, top: 250, right: 145, bottom: 266 }, T_PRIMARY, 0x20);
        draw_text_gdi(mem_dc, &format!("({pct}%)"), RECT { left: 125, top: 250, right: 240, bottom: 266 }, T_RUST, 0x20);

        // Page file card text
        let pf_line = match state.stats.used_pagefile() {
            Some((used, total, pf_pct)) => format!(
                "{} / {} GB ({}%)",
                MemoryStats::format_gb(used),
                MemoryStats::format_gb(total),
                pf_pct
            ),
            None => "—".to_string(),
        };
        draw_text_gdi(mem_dc, "Page file", RECT { left: 30, top: 290, right: 240, bottom: 306 }, T_MUTED, 0x20);
        draw_text_gdi(mem_dc, &pf_line, RECT { left: 30, top: 308, right: 240, bottom: 324 }, T_PRIMARY, 0x20);

        // Floating dropdown menu (drawn LAST so it sits on top!)
        if state.menu_open {
            let mut g2: *mut c_void = null_mut();
            GdipCreateFromHDC(mem_dc, &mut g2);
            GdipSetSmoothingMode(g2, SMOOTHING_MODE_ANTI_ALIAS);

            fill_round_rect(g2, R_MENU.0 as f32, R_MENU.1 as f32, (R_MENU.2 - R_MENU.0) as f32, (R_MENU.3 - R_MENU.1) as f32, 10.0, C_BG_MENU);
            stroke_round_rect(g2, R_MENU.0 as f32, R_MENU.1 as f32, (R_MENU.2 - R_MENU.0) as f32, (R_MENU.3 - R_MENU.1) as f32, 10.0, C_BORDER_CARD, 1.0);

            if state.hover == Hit::MenuRam {
                fill_round_rect(g2, R_MENU_RAM.0 as f32, R_MENU_RAM.1 as f32, (R_MENU_RAM.2 - R_MENU_RAM.0) as f32, (R_MENU_RAM.3 - R_MENU_RAM.1) as f32, 6.0, C_BG_HOVER);
            } else if state.hover == Hit::MenuRamCache {
                fill_round_rect(g2, R_MENU_RAM_CACHE.0 as f32, R_MENU_RAM_CACHE.1 as f32, (R_MENU_RAM_CACHE.2 - R_MENU_RAM_CACHE.0) as f32, (R_MENU_RAM_CACHE.3 - R_MENU_RAM_CACHE.1) as f32, 6.0, C_BG_HOVER);
            }

            // Radio circles
            let mut b_track: *mut c_void = null_mut();
            let mut b_rust: *mut c_void = null_mut();
            GdipCreateSolidFill(C_TRACK_RING, &mut b_track);
            GdipCreateSolidFill(C_ACCENT_RUST, &mut b_rust);

            GdipFillEllipse(g2, b_track, 74.0, 216.0, 14.0, 14.0);
            if state.selected_mode == CleanMode::Ram {
                GdipFillEllipse(g2, b_rust, 78.0, 220.0, 6.0, 6.0);
            }

            GdipFillEllipse(g2, b_track, 74.0, 242.0, 14.0, 14.0);
            if state.selected_mode == CleanMode::RamAndCache {
                GdipFillEllipse(g2, b_rust, 78.0, 246.0, 6.0, 6.0);
            }

            GdipDeleteBrush(b_track);
            GdipDeleteBrush(b_rust);
            GdipDeleteGraphics(g2);

            draw_text_gdi(mem_dc, "RAM", RECT { left: 96, top: R_MENU_RAM.1, right: 200, bottom: R_MENU_RAM.3 }, T_SECONDARY, 0x24);
            draw_text_gdi(mem_dc, "RAM + Cache", RECT { left: 96, top: R_MENU_RAM_CACHE.1, right: 200, bottom: R_MENU_RAM_CACHE.3 }, T_SECONDARY, 0x24);
        }

        SelectObject(mem_dc, f_old);
        DeleteObject(f_title);
        DeleteObject(f_pct);
        DeleteObject(f_btn);
        DeleteObject(f_small);

        windows_sys::Win32::Graphics::Gdi::BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, 0x00CC0020);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                SetTimer(hwnd, TIMER_ID, 1000, None);
                0
            }
            WM_ERASEBKGND => 1,
            WM_TIMER => {
                if let Some(st) = (*(&raw mut STATE)).as_mut() {
                    if let Ok(s) = query_memory_stats() {
                        st.stats = s;
                    }
                    if st.status_ticks > 0 {
                        st.status_ticks -= 1;
                        if st.status_ticks == 0 {
                            st.status = None;
                        }
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_NCHITTEST => {
                let x = (lparam & 0xFFFF) as i16 as i32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let mut pt = POINT { x, y };
                windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
                if pt.y >= 0 && pt.y < TITLEBAR_H && pt.x < R_MIN.0 {
                    HTCAPTION as isize
                } else {
                    HTCLIENT as isize
                }
            }
            WM_MOUSEMOVE => {
                let x = (lparam & 0xFFFF) as i16 as i32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                if let Some(st) = (*(&raw mut STATE)).as_mut() {
                    if !st.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut tme);
                        st.tracking_mouse = true;
                    }
                    let new_hover = hit_test(x, y, st.menu_open);
                    if new_hover != st.hover {
                        st.hover = new_hover;
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Some(st) = (*(&raw mut STATE)).as_mut() {
                    st.tracking_mouse = false;
                    if st.hover != Hit::None {
                        st.hover = Hit::None;
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_LBUTTONDOWN => {
                let x = (lparam & 0xFFFF) as i16 as i32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                if let Some(st) = (*(&raw mut STATE)).as_mut() {
                    match hit_test(x, y, st.menu_open) {
                        Hit::Min => {
                            ShowWindow(hwnd, SW_MINIMIZE);
                        }
                        Hit::Close => {
                            PostQuitMessage(0);
                        }
                        Hit::DropBtn => {
                            st.menu_open = !st.menu_open;
                            InvalidateRect(hwnd, null(), 0);
                        }
                        Hit::MenuRam => {
                            st.selected_mode = CleanMode::Ram;
                            st.menu_open = false;
                            InvalidateRect(hwnd, null(), 0);
                        }
                        Hit::MenuRamCache => {
                            st.selected_mode = CleanMode::RamAndCache;
                            st.menu_open = false;
                            InvalidateRect(hwnd, null(), 0);
                        }
                        Hit::ClearBtn => {
                            st.menu_open = false;
                            match clean_memory(st.selected_mode) {
                                Ok(freed) => {
                                    let mb = freed as f64 / (1024.0 * 1024.0);
                                    let msg = if mb >= 1.0 {
                                        format!("Freed {:.0} MB ({})", mb, st.selected_mode.short_label())
                                    } else {
                                        format!("Cleaned ({})", st.selected_mode.short_label())
                                    };
                                    st.status = Some((msg, false));
                                    st.status_ticks = 4;
                                }
                                Err(err) => {
                                    st.status = Some((err.message(), true));
                                    st.status_ticks = 5;
                                }
                            }
                            if let Ok(s) = query_memory_stats() {
                                st.stats = s;
                            }
                            InvalidateRect(hwnd, null(), 0);
                        }
                        Hit::None => {
                            if st.menu_open {
                                st.menu_open = false;
                                InvalidateRect(hwnd, null(), 0);
                            }
                        }
                    }
                }
                0
            }
            WM_PAINT => {
                if let Some(st) = (*(&raw const STATE)).as_ref() {
                    paint(hwnd, st);
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

fn main() {
    unsafe {
        let mut gdip_token: usize = 0;
        let input = GdiplusStartupInput {
            gdiplus_version: 1,
            debug_event_callback: null_mut(),
            suppress_background_thread: 0,
            suppress_external_codecs: 0,
        };
        GdiplusStartup(&mut gdip_token, &input, null_mut());

        let hinstance = GetModuleHandleW(null());
        let icon = LoadImageW(hinstance, 1 as *const u16, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED);

        STATE = Some(AppState {
            stats: query_memory_stats().unwrap_or(MemoryStats {
                total_phys: 0,
                avail_phys: 0,
                load_pct: 0,
                total_pagefile: 0,
                avail_pagefile: 0,
            }),
            selected_mode: CleanMode::RamAndCache,
            menu_open: false,
            hover: Hit::None,
            status: None,
            status_ticks: 0,
            icon,
            tracking_mouse: false,
        });

        let class_name = wide("RSRamCleanerWin32");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: icon,
        };
        RegisterClassExW(&wc);

        let sx = (GetSystemMetrics(SM_CXSCREEN) - WIN_W) / 2;
        let sy = (GetSystemMetrics(SM_CYSCREEN) - WIN_H) / 2;
        let title = wide("RS Ram Cleaner");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            sx,
            sy,
            WIN_W,
            WIN_H,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        ShowWindow(hwnd, SW_SHOW);

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        GdiplusShutdown(gdip_token);
    }
}
