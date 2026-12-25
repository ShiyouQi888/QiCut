//! Native Direct2D + DirectWrite anti-aliased rendering helpers for QiCut's Win32 UI.
//!
//! Uses `ID2D1DCRenderTarget` bound directly to the active double-buffered Win32 `HDC`,
//! so anti-aliased vector shapes, icons, switches, sliders, waveforms, and DirectWrite
//! text compose seamlessly alongside existing GDI thumbnail/frame blits without any
//! browser or WebView runtime.

use std::cell::RefCell;

use windows_sys::Win32::Foundation::{COLORREF, RECT};
use windows_numerics::Vector2 as D2D_POINT_2F;
use windows::Win32::{
    Graphics::{
        Direct2D::{
            Common::{
                D2D_RECT_F, D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
                D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_OPEN, D2D1_FIGURE_END_CLOSED,
            },
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP,
            D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
            D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES,
            D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
            D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE, D2D1CreateFactory,
            ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget, ID2D1StrokeStyle,
        },
        DirectWrite::{
            DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
            DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
        },
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        Gdi::HDC,
    },
};
use windows::core::{PCWSTR, w};

/// Convert Win32 `COLORREF` (`0x00BB_GGRR`) to linear-friendly `D2D1_COLOR_F`.
#[inline]
pub(super) fn qicut_colorref_to_d2d(color: COLORREF, alpha: f32) -> D2D1_COLOR_F {
    let r = (color & 0xFF) as f32 / 255.0;
    let g = ((color >> 8) & 0xFF) as f32 / 255.0;
    let b = ((color >> 16) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r, g, b, a: alpha }
}

/// Cached per-thread Direct2D + DirectWrite resources.
struct QiCutD2DContext {
    factory: ID2D1Factory,
    target: ID2D1DCRenderTarget,
    stroke_round: ID2D1StrokeStyle,
    dwrite: IDWriteFactory,
    font_ui: IDWriteTextFormat,
    font_ui_medium: IDWriteTextFormat,
    font_ui_small: IDWriteTextFormat,
    font_mono: IDWriteTextFormat,
    font_brand: IDWriteTextFormat,
}

impl QiCutD2DContext {
    fn new() -> Option<Self> {
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.ok()?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: Default::default(),
        };
        let target = unsafe { factory.CreateDCRenderTarget(&props) }.ok()?;
        unsafe {
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
        }
        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 2.0,
            dashStyle: Default::default(),
            dashOffset: 0.0,
        };
        let stroke_round = unsafe { factory.CreateStrokeStyle(&stroke_props, None) }.ok()?;
        let dwrite: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.ok()?;

        let font_ui =
            Self::create_format(&dwrite, w!("Segoe UI"), DWRITE_FONT_WEIGHT_NORMAL, 13.0)?;
        let font_ui_medium =
            Self::create_format(&dwrite, w!("Segoe UI"), DWRITE_FONT_WEIGHT_MEDIUM, 13.0)?;
        let font_ui_small =
            Self::create_format(&dwrite, w!("Segoe UI"), DWRITE_FONT_WEIGHT_NORMAL, 11.5)?;
        let font_mono =
            Self::create_format(&dwrite, w!("Consolas"), DWRITE_FONT_WEIGHT_NORMAL, 12.0)?;
        let font_brand =
            Self::create_format(&dwrite, w!("Segoe UI"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.5)?;

        Some(Self {
            factory,
            target,
            stroke_round,
            dwrite,
            font_ui,
            font_ui_medium,
            font_ui_small,
            font_mono,
            font_brand,
        })
    }

    fn create_format(
        dwrite: &IDWriteFactory,
        family: PCWSTR,
        weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
        size: f32,
    ) -> Option<IDWriteTextFormat> {
        let format = unsafe {
            dwrite.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!(""),
            )
        }
        .ok()?;
        unsafe {
            let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        }
        Some(format)
    }

    fn with_target<R>(
        &self,
        hdc: windows_sys::Win32::Graphics::Gdi::HDC,
        bounds: RECT,
        draw: impl FnOnce(&ID2D1DCRenderTarget) -> R,
    ) -> Option<R> {
        if bounds.right <= bounds.left || bounds.bottom <= bounds.top {
            return None;
        }
        let d2d_hdc = HDC(hdc as _);
        unsafe {
            let native_bounds = windows::Win32::Foundation::RECT {
                left: bounds.left, top: bounds.top, right: bounds.right, bottom: bounds.bottom,
            };
            self.target.BindDC(d2d_hdc, &native_bounds).ok()?;
            self.target.BeginDraw();
        }
        let result = draw(&self.target);
        let ended = unsafe { self.target.EndDraw(None, None) };
        if ended.is_ok() { Some(result) } else { None }
    }
}

thread_local! {
    static QICUT_D2D_CTX: RefCell<Option<Option<QiCutD2DContext>>> = const { RefCell::new(None) };
}

fn with_d2d_ctx<R>(f: impl FnOnce(&QiCutD2DContext) -> R) -> Option<R> {
    QICUT_D2D_CTX.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(QiCutD2DContext::new());
        }
        slot.as_ref()?.as_ref().map(f)
    })
}

/// Text role for DirectWrite typography hierarchy.
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(super) enum QiCutD2DTextStyle {
    Ui,
    UiMedium,
    UiSmall,
    Mono,
    Brand,
}

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(super) enum QiCutD2DTextAlign {
    Left,
    Center,
    Right,
}

#[inline]
fn rect_to_d2d(rect: RECT) -> D2D_RECT_F {
    D2D_RECT_F {
        left: rect.left as f32,
        top: rect.top as f32,
        right: rect.right as f32,
        bottom: rect.bottom as f32,
    }
}

#[inline]
fn local_rect(rect: RECT) -> RECT {
    RECT {
        left: 0,
        top: 0,
        right: (rect.right - rect.left).max(1),
        bottom: (rect.bottom - rect.top).max(1),
    }
}

#[inline]
fn expand_bounds(rect: RECT, pad: i32) -> RECT {
    RECT {
        left: rect.left - pad,
        top: rect.top - pad,
        right: rect.right + pad,
        bottom: rect.bottom + pad,
    }
}

/// Anti-aliased filled rounded rectangle. Returns `false` if D2D is unavailable.
pub(super) fn qicut_d2d_fill_rounded_rect(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    color: COLORREF,
    radius: f32,
    alpha: f32,
) -> bool {
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return true;
    }
    let bind = expand_bounds(rect, 1);
    let r = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: (rect.left - bind.left) as f32,
            top: (rect.top - bind.top) as f32,
            right: (rect.right - bind.left) as f32,
            bottom: (rect.bottom - bind.top) as f32,
        },
        radiusX: radius,
        radiusY: radius,
    };
    with_d2d_ctx(|ctx| {
        ctx.with_target(hdc, bind, |rt| unsafe {
            if let Ok(brush) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(color, alpha), None)
            {
                rt.FillRoundedRectangle(&r, &brush);
            }
        })
        .is_some()
    })
    .unwrap_or(false)
}

/// Anti-aliased stroked rounded rectangle with crisp 1px (or custom) hairline.
pub(super) fn qicut_d2d_stroke_rounded_rect(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    color: COLORREF,
    radius: f32,
    stroke_width: f32,
    alpha: f32,
) -> bool {
    if rect.right <= rect.left + 1 || rect.bottom <= rect.top + 1 {
        return true;
    }
    let pad = (stroke_width.ceil() as i32).max(1) + 1;
    let bind = expand_bounds(rect, pad);
    let inset = stroke_width * 0.5;
    let r = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: (rect.left - bind.left) as f32 + inset,
            top: (rect.top - bind.top) as f32 + inset,
            right: (rect.right - bind.left) as f32 - inset,
            bottom: (rect.bottom - bind.top) as f32 - inset,
        },
        radiusX: (radius - inset).max(0.0),
        radiusY: (radius - inset).max(0.0),
    };
    with_d2d_ctx(|ctx| {
        ctx.with_target(hdc, bind, |rt| unsafe {
            if let Ok(brush) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(color, alpha), None)
            {
                rt.DrawRoundedRectangle(&r, &brush, stroke_width, None);
            }
        })
        .is_some()
    })
    .unwrap_or(false)
}

/// Anti-aliased filled + stroked rounded rectangle in a single BeginDraw/EndDraw pass.
pub(super) fn qicut_d2d_fill_stroke_rounded_rect(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    fill_color: COLORREF,
    fill_alpha: f32,
    border_color: COLORREF,
    border_alpha: f32,
    radius: f32,
    stroke_width: f32,
) -> bool {
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return true;
    }
    let pad = (stroke_width.ceil() as i32).max(1) + 1;
    let bind = expand_bounds(rect, pad);
    let inset = stroke_width * 0.5;
    let r = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: (rect.left - bind.left) as f32,
            top: (rect.top - bind.top) as f32,
            right: (rect.right - bind.left) as f32,
            bottom: (rect.bottom - bind.top) as f32,
        },
        radiusX: radius,
        radiusY: radius,
    };
    let rs = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: r.rect.left + inset,
            top: r.rect.top + inset,
            right: r.rect.right - inset,
            bottom: r.rect.bottom - inset,
        },
        radiusX: (radius - inset).max(0.0),
        radiusY: (radius - inset).max(0.0),
    };
    with_d2d_ctx(|ctx| {
        ctx.with_target(hdc, bind, |rt| unsafe {
            if let Ok(fb) =
                rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(fill_color, fill_alpha), None)
            {
                rt.FillRoundedRectangle(&r, &fb);
            }
            if stroke_width > 0.0
                && let Ok(bb) = rt
                    .CreateSolidColorBrush(&qicut_colorref_to_d2d(border_color, border_alpha), None)
            {
                rt.DrawRoundedRectangle(&rs, &bb, stroke_width, None);
            }
        })
        .is_some()
    })
    .unwrap_or(false)
}

/// Anti-aliased filled circle centered at `(cx, cy)`.
pub(super) fn qicut_d2d_fill_circle(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    cx: f32,
    cy: f32,
    radius: f32,
    color: COLORREF,
    alpha: f32,
) -> bool {
    let pad = radius.ceil() as i32 + 2;
    let bind = RECT {
        left: cx.floor() as i32 - pad,
        top: cy.floor() as i32 - pad,
        right: cx.ceil() as i32 + pad,
        bottom: cy.ceil() as i32 + pad,
    };
    let ellipse = D2D1_ELLIPSE {
        point: D2D_POINT_2F {
            X: cx - bind.left as f32,
            Y: cy - bind.top as f32,
        },
        radiusX: radius,
        radiusY: radius,
    };
    with_d2d_ctx(|ctx| {
        ctx.with_target(hdc, bind, |rt| unsafe {
            if let Ok(brush) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(color, alpha), None)
            {
                rt.FillEllipse(&ellipse, &brush);
            }
        })
        .is_some()
    })
    .unwrap_or(false)
}

/// Anti-aliased toggle switch (DaVinci Resolve style: crisp slim track + smooth knob).
pub(super) fn qicut_d2d_draw_switch(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    enabled: bool,
    track_on: COLORREF,
    track_off: COLORREF,
    border_off: COLORREF,
    knob_color: COLORREF,
) -> bool {
    let bind = expand_bounds(rect, 2);
    let h = (rect.bottom - rect.top) as f32;
    let radius = h * 0.5;
    let track_rect = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: (rect.left - bind.left) as f32,
            top: (rect.top - bind.top) as f32,
            right: (rect.right - bind.left) as f32,
            bottom: (rect.bottom - bind.top) as f32,
        },
        radiusX: radius,
        radiusY: radius,
    };
    let knob_r = (h * 0.5 - 2.5).max(3.0);
    let knob_cx = if enabled {
        track_rect.rect.right - radius
    } else {
        track_rect.rect.left + radius
    };
    let knob_cy = (track_rect.rect.top + track_rect.rect.bottom) * 0.5;
    let knob = D2D1_ELLIPSE {
        point: D2D_POINT_2F {
            X: knob_cx,
            Y: knob_cy,
        },
        radiusX: knob_r,
        radiusY: knob_r,
    };
    with_d2d_ctx(|ctx| {
        ctx.with_target(hdc, bind, |rt| unsafe {
            let bg = if enabled { track_on } else { track_off };
            if let Ok(bg_brush) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(bg, 1.0), None) {
                rt.FillRoundedRectangle(&track_rect, &bg_brush);
            }
            if !enabled
                && let Ok(border_brush) =
                    rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(border_off, 1.0), None)
            {
                let inner = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: track_rect.rect.left + 0.5,
                        top: track_rect.rect.top + 0.5,
                        right: track_rect.rect.right - 0.5,
                        bottom: track_rect.rect.bottom - 0.5,
                    },
                    radiusX: (radius - 0.5).max(0.0),
                    radiusY: (radius - 0.5).max(0.0),
                };
                rt.DrawRoundedRectangle(&inner, &border_brush, 1.0, None);
            }
            if let Ok(kb) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(knob_color, 1.0), None)
            {
                rt.FillEllipse(&knob, &kb);
            }
        })
        .is_some()
    })
    .unwrap_or(false)
}

/// Anti-aliased horizontal slider track + accent fill + crisp circular thumb.
pub(super) fn qicut_d2d_draw_slider(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    start_x: i32,
    end_x: i32,
    center_y: i32,
    knob_x: i32,
    track_color: COLORREF,
    fill_color: COLORREF,
    knob_color: COLORREF,
    knob_border: COLORREF,
) -> bool {
    if end_x <= start_x {
        return true;
    }
    let bind = RECT {
        left: start_x - 8,
        top: center_y - 9,
        right: end_x + 8,
        bottom: center_y + 9,
    };
    let cy = (center_y - bind.top) as f32;
    let track_h = 3.0_f32;
    let track_r = 1.5_f32;
    let track = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: (start_x - bind.left) as f32,
            top: cy - track_h * 0.5,
            right: (end_x - bind.left) as f32,
            bottom: cy + track_h * 0.5,
        },
        radiusX: track_r,
        radiusY: track_r,
    };
    let kx = (knob_x.clamp(start_x, end_x) - bind.left) as f32;
    let filled = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            right: kx,
            ..track.rect
        },
        radiusX: track_r,
        radiusY: track_r,
    };
    let knob = D2D1_ELLIPSE {
        point: D2D_POINT_2F { X: kx, Y: cy },
        radiusX: 5.5,
        radiusY: 5.5,
    };
    with_d2d_ctx(|ctx| {
        ctx.with_target(hdc, bind, |rt| unsafe {
            if let Ok(tb) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(track_color, 1.0), None)
            {
                rt.FillRoundedRectangle(&track, &tb);
            }
            if kx > track.rect.left
                && let Ok(fb) =
                    rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(fill_color, 1.0), None)
            {
                rt.FillRoundedRectangle(&filled, &fb);
            }
            if let Ok(kb) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(knob_color, 1.0), None)
            {
                rt.FillEllipse(&knob, &kb);
            }
            if let Ok(bb) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(knob_border, 1.0), None)
            {
                rt.DrawEllipse(&knob, &bb, 1.0, None);
            }
        })
        .is_some()
    })
    .unwrap_or(false)
}

/// Anti-aliased geometric brand mark: rounded amber badge + crisp vector play-cut triangle.
pub(super) fn qicut_d2d_draw_brand_mark(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    accent: COLORREF,
    glyph_color: COLORREF,
) -> bool {
    let bind = expand_bounds(rect, 2);
    let ox = (rect.left - bind.left) as f32;
    let oy = (rect.top - bind.top) as f32;
    let w = (rect.right - rect.left) as f32;
    let h = (rect.bottom - rect.top) as f32;
    let badge = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: ox,
            top: oy,
            right: ox + w,
            bottom: oy + h,
        },
        radiusX: 5.0,
        radiusY: 5.0,
    };
    with_d2d_ctx(|ctx| {
        ctx.with_target(hdc, bind, |rt| unsafe {
            if let Ok(ab) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(accent, 1.0), None) {
                rt.FillRoundedRectangle(&badge, &ab);
            }
            if let Ok(geo) = ctx.factory.CreatePathGeometry()
                && let Ok(sink) = geo.Open()
            {
                let p0 = D2D_POINT_2F {
                    X: ox + w * 0.36,
                    Y: oy + h * 0.25,
                };
                let p1 = D2D_POINT_2F {
                    X: ox + w * 0.74,
                    Y: oy + h * 0.50,
                };
                let p2 = D2D_POINT_2F {
                    X: ox + w * 0.36,
                    Y: oy + h * 0.75,
                };
                sink.BeginFigure(
                    p0,
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddLine(p1);
                sink.AddLine(p2);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                if sink.Close().is_ok()
                    && let Ok(gb) =
                        rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(glyph_color, 1.0), None)
                {
                    rt.FillGeometry(&geo, &gb, None);
                }
            }
        })
        .is_some()
    })
    .unwrap_or(false)
}

/// Anti-aliased vector search magnifying glass icon.
pub(super) fn qicut_d2d_draw_search_icon(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    x: i32,
    y: i32,
    color: COLORREF,
) -> bool {
    let bind = RECT {
        left: x - 2,
        top: y - 2,
        right: x + 16,
        bottom: y + 16,
    };
    let ox = (x - bind.left) as f32;
    let oy = (y - bind.top) as f32;
    let lens = D2D1_ELLIPSE {
        point: D2D_POINT_2F {
            X: ox + 4.8,
            Y: oy + 4.8,
        },
        radiusX: 4.2,
        radiusY: 4.2,
    };
    with_d2d_ctx(|ctx| {
        ctx.with_target(hdc, bind, |rt| unsafe {
            if let Ok(brush) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(color, 1.0), None) {
                rt.DrawEllipse(&lens, &brush, 1.4, None);
                rt.DrawLine(
                    D2D_POINT_2F {
                        X: ox + 8.0,
                        Y: oy + 8.0,
                    },
                    D2D_POINT_2F {
                        X: ox + 12.2,
                        Y: oy + 12.2,
                    },
                    &brush,
                    1.5,
                    Some(&ctx.stroke_round),
                );
            }
        })
        .is_some()
    })
    .unwrap_or(false)
}

/// Anti-aliased vector polyline paths using round caps and round joins.
pub(super) fn qicut_d2d_draw_stroke_paths(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    origin_x: f32,
    origin_y: f32,
    bounds: RECT,
    paths: &[&[(i32, i32)]],
    color: COLORREF,
    stroke_width: f32,
) -> bool {
    let bind = expand_bounds(bounds, 2);
    let ox = origin_x - bind.left as f32;
    let oy = origin_y - bind.top as f32;
    with_d2d_ctx(|ctx| {
        ctx.with_target(hdc, bind, |rt| unsafe {
            let Ok(brush) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(color, 1.0), None)
            else {
                return;
            };
            for path in paths {
                let Some((first, rest)) = path.split_first() else {
                    continue;
                };
                if let Ok(geo) = ctx.factory.CreatePathGeometry()
                    && let Ok(sink) = geo.Open()
                {
                    sink.BeginFigure(
                        D2D_POINT_2F {
                            X: ox + first.0 as f32,
                            Y: oy + first.1 as f32,
                        },
                        D2D1_FIGURE_BEGIN_HOLLOW,
                    );
                    for &(dx, dy) in rest {
                        sink.AddLine(D2D_POINT_2F {
                            X: ox + dx as f32,
                            Y: oy + dy as f32,
                        });
                    }
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    if sink.Close().is_ok() {
                        rt.DrawGeometry(&geo, &brush, stroke_width, Some(&ctx.stroke_round));
                    }
                }
            }
        })
        .is_some()
    })
    .unwrap_or(false)
}

/// Anti-aliased DirectWrite text with ClearType, alignment, and hard clipping.
pub(super) fn qicut_d2d_draw_text(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    text: &str,
    color: COLORREF,
    style: QiCutD2DTextStyle,
    align: QiCutD2DTextAlign,
) -> bool {
    if text.is_empty() || rect.right <= rect.left || rect.bottom <= rect.top {
        return true;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let local = local_rect(rect);
    let d2d_rect = rect_to_d2d(local);
    let dwrite_align = match align {
        QiCutD2DTextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
        QiCutD2DTextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
        QiCutD2DTextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
    };
    with_d2d_ctx(|ctx| {
        let format = match style {
            QiCutD2DTextStyle::Ui => &ctx.font_ui,
            QiCutD2DTextStyle::UiMedium => &ctx.font_ui_medium,
            QiCutD2DTextStyle::UiSmall => &ctx.font_ui_small,
            QiCutD2DTextStyle::Mono => &ctx.font_mono,
            QiCutD2DTextStyle::Brand => &ctx.font_brand,
        };
        unsafe {
            let _ = format.SetTextAlignment(dwrite_align);
        }
        let _ = &ctx.dwrite;
        ctx.with_target(hdc, rect, |rt| unsafe {
            if let Ok(brush) = rt.CreateSolidColorBrush(&qicut_colorref_to_d2d(color, 1.0), None) {
                let render_target: &ID2D1RenderTarget = rt;
                render_target.DrawText(
                    &wide,
                    format,
                    &d2d_rect,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    Default::default(),
                );
            }
        })
        .is_some()
    })
    .unwrap_or(false)
}
