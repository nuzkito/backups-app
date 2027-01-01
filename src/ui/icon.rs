//! Application icon, rendered from the vector logo (`logo::paint`), without opening any window.
//!
//! Writes `assets/icon.ico` (the executable), `assets/icon.png` (the window
//! icon) and `assets/icon.svg` (the logo as a vector image). Run with `make icon` after a change
//! to the logo, and commit the three files.

use std::fmt::Write as _;
use std::path::Path;

use eframe::egui::{self, Color32, Shape, Stroke, StrokeKind, epaint};
use egui_kittest::Harness;
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{ExtendedColorType, RgbaImage};

use super::logo;

/// Sizes in pixels of the images in the `.ico` file: the sizes that Windows uses for the
/// window, the taskbar, the Start menu, Explorer and the shortcuts, at the usual scales.
const ICO_SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

fn render_logo(size_px: u32) -> RgbaImage {
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::splat(logo::SIZE))
        .with_pixels_per_point(size_px as f32 / logo::SIZE)
        .wgpu()
        // The harness puts the UI in a panel: without a fill, it does not paint a background.
        .with_context_setup(|ctx| {
            ctx.all_styles_mut(|style| style.visuals.panel_fill = egui::Color32::TRANSPARENT);
        })
        .build_ui(|ui| {
            // The panel has a margin: an area at the origin puts the logo in the whole image.
            egui::Area::new(egui::Id::unique("logo"))
                .fixed_pos(egui::Pos2::ZERO)
                .fade_in(false)
                .show(ui.ctx(), logo::paint);
        });
    harness.run_steps(2);
    let image = harness.render().expect("cannot render the logo");
    assert_eq!(
        image.dimensions(),
        (size_px, size_px),
        "unexpected icon size"
    );
    image
}

/// In points, with the logo at the origin.
fn logo_shapes() -> Vec<Shape> {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::splat(logo::SIZE),
        )),
        ..Default::default()
    };
    // An area is not painted on its first frame (egui measures it): paint two frames.
    let mut output = egui::FullOutput::default();
    for _ in 0..2 {
        output = ctx.run_ui(input.clone(), |ui| {
            egui::Area::new(egui::Id::unique("logo"))
                .fixed_pos(egui::Pos2::ZERO)
                .fade_in(false)
                .show(ui.ctx(), logo::paint);
        });
        // The font texture is not necessary for the SVG.
        output.textures_delta.clear();
    }
    output
        .shapes
        .into_iter()
        .map(|clipped| clipped.shape)
        .collect()
}

fn logo_svg() -> String {
    let mut body = String::new();
    for shape in logo_shapes() {
        write_shape(&mut body, shape);
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{s}\" height=\"{s}\" \
         viewBox=\"0 0 {s} {s}\">\n{body}</svg>\n",
        s = decimal(logo::SIZE)
    )
}

fn write_shape(svg: &mut String, shape: Shape) {
    match shape {
        Shape::Noop => {}
        Shape::Vec(shapes) => shapes.into_iter().for_each(|shape| write_shape(svg, shape)),
        Shape::Rect(rect) => write_rect_shape(svg, &rect),
        Shape::Circle(circle) => write_circle(svg, &circle),
        Shape::Path(path) => write_line(svg, &path),
        other => panic!("shape not supported in the SVG: {other:?}"),
    }
}

fn write_rect_shape(svg: &mut String, shape: &epaint::RectShape) {
    // egui uses the same radius for the four corners in the logo.
    let corner_radius = f32::from(shape.corner_radius.nw);
    if shape.fill != Color32::TRANSPARENT {
        write_rect(svg, shape.rect, corner_radius, &fill(shape.fill));
    }
    if !shape.stroke.is_empty() {
        // The SVG stroke is on the middle of the outline: move the outline to put the stroke on
        // the side that egui uses.
        let offset = match shape.stroke_kind {
            StrokeKind::Inside => -shape.stroke.width / 2.0,
            StrokeKind::Middle => 0.0,
            StrokeKind::Outside => shape.stroke.width / 2.0,
        };
        let outline = shape.rect.expand(offset);
        write_rect(svg, outline, corner_radius + offset, &stroke(shape.stroke));
    }
}

fn write_rect(svg: &mut String, rect: egui::Rect, corner_radius: f32, paint: &str) {
    let _ = writeln!(
        svg,
        "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" {paint}/>",
        decimal(rect.min.x),
        decimal(rect.min.y),
        decimal(rect.width()),
        decimal(rect.height()),
        decimal(corner_radius.max(0.0)),
    );
}

fn write_circle(svg: &mut String, circle: &epaint::CircleShape) {
    let geometry = format!(
        "cx=\"{}\" cy=\"{}\" r=\"{}\"",
        decimal(circle.center.x),
        decimal(circle.center.y),
        decimal(circle.radius)
    );
    if circle.fill != Color32::TRANSPARENT {
        let _ = writeln!(svg, "  <circle {geometry} {}/>", fill(circle.fill));
    }
    if !circle.stroke.is_empty() {
        let _ = writeln!(svg, "  <circle {geometry} {}/>", stroke(circle.stroke));
    }
}

fn write_line(svg: &mut String, path: &epaint::PathShape) {
    assert!(
        !path.closed && path.fill == Color32::TRANSPARENT,
        "unsupported path"
    );
    let epaint::ColorMode::Solid(color) = path.stroke.color else {
        panic!("unsupported path color");
    };
    let points: Vec<String> = path
        .points
        .iter()
        .map(|point| format!("{},{}", decimal(point.x), decimal(point.y)))
        .collect();
    let _ = writeln!(
        svg,
        "  <polyline points=\"{}\" {} stroke-linejoin=\"round\"/>",
        points.join(" "),
        stroke(Stroke::new(path.stroke.width, color)),
    );
}

fn fill(color: Color32) -> String {
    format!("fill=\"{}\"", hex(color))
}

fn stroke(stroke: Stroke) -> String {
    format!(
        "fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"",
        hex(stroke.color),
        decimal(stroke.width)
    )
}

fn hex(color: Color32) -> String {
    assert!(color.is_opaque(), "the logo uses opaque colors only");
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

/// At most 3 decimals, and no trailing zeros.
fn decimal(value: f32) -> String {
    let rounded = format!("{value:.3}");
    rounded
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

#[test]
#[ignore = "generates the icon: make icon"]
fn icon() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let images: Vec<RgbaImage> = ICO_SIZES.iter().map(|&size| render_logo(size)).collect();

    let largest = images.last().unwrap();
    let corner_outside_the_rounded_logo = largest.get_pixel(0, 0);
    let [.., alpha] = corner_outside_the_rounded_logo.0;
    assert_eq!(alpha, 0, "the background is not transparent");

    let frames: Vec<IcoFrame> = images
        .iter()
        .map(|image| {
            IcoFrame::as_png(
                image.as_raw(),
                image.width(),
                image.height(),
                ExtendedColorType::Rgba8,
            )
            .unwrap()
        })
        .collect();
    let ico = std::fs::File::create(assets.join("icon.ico")).unwrap();
    IcoEncoder::new(ico).encode_images(&frames).unwrap();
    largest.save(assets.join("icon.png")).unwrap();
    std::fs::write(assets.join("icon.svg"), logo_svg()).unwrap();

    println!("{}", assets.join("icon.ico").display());
    println!("{}", assets.join("icon.png").display());
    println!("{}", assets.join("icon.svg").display());
}
