//! Effects on text objects: blends between texts (and a text and a
//! shape), extrusions of text, and Break Apart of artistic text.

use crate::app::App;
use tracedraw_core::geometry::Shape as _;
use tracedraw_core::geometry::Vec2;
use tracedraw_core::{
    document::{spans_text, ShapeKind},
    geometry::{Point, Rect},
    live::Effect,
    Color, Fill, ShapeId,
};

fn text(app: &mut App, at: Point, s: &str) -> ShapeId {
    // Letters' outlines come from the text engine, as in the app.
    tracedraw_text::install();
    app.start_text(at, None);
    app.text_insert(s);
    let id = app.text_edit.as_ref().expect("editing").shape;
    app.finish_text();
    app.run(tracedraw_core::Command::SetFill {
        shapes: vec![id],
        fill: Fill::Solid(Color::rgb8(200, 30, 30)),
    });
    id
}

fn center(app: &App, id: ShapeId) -> Point {
    app.doc().find_shape(id).expect("shape").bounds().center()
}

fn apply_arch_envelope(app: &mut App, id: ShapeId) {
    let b = app.doc().find_shape(id).expect("shape").bounds();
    let mut f = tracedraw_core::envelope::Frame::around(b);
    let h = b.height();
    f.move_node(
        5,
        Vec2::new(0.0, h * 0.3),
        tracedraw_core::envelope::Mode::SingleArc,
    );
    f.reshape_side(2, tracedraw_core::envelope::Mode::SingleArc);
    app.run(tracedraw_core::Command::SetEffects {
        shape: id,
        effects: vec![Effect::Envelope {
            nodes: f.nodes,
            keep_lines: false,
            handles: f.handles,
            corners: f.corners.to_vec(),
            mapping: Default::default(),
            reference: None,
        }],
    });
}

#[test]
fn break_apart_splits_text_into_lines_words_then_letters() {
    let mut app = App::headless();
    let texts = |app: &App| -> Vec<(String, Point)> {
        app.selection
            .iter()
            .filter_map(|id| app.doc().find_shape(*id))
            .filter_map(|s| match &s.kind {
                ShapeKind::Text { spans, origin, .. } => Some((spans_text(spans), *origin)),
                _ => None,
            })
            .collect()
    };
    // Two lines: one object per line, the second below the first.
    let id = text(&mut app, Point::new(20.0, 200.0), "one two\nthree");
    app.select(vec![id]);
    app.break_apart();
    let got = texts(&app);
    assert_eq!(
        got.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(),
        ["one two", "three"]
    );
    assert!(got[1].1.y < got[0].1.y, "{got:?}");
    assert_eq!(app.engine.undo_label(), Some("Break Apart"));
    // One line: words, side by side, keeping the fill.
    let first = app.selection[0];
    app.select(vec![first]);
    app.break_apart();
    let got = texts(&app);
    assert_eq!(
        got.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(),
        ["one", "two"]
    );
    assert!(got[1].1.x > got[0].1.x + 1.0);
    assert!((got[1].1.y - got[0].1.y).abs() < 1e-6);
    for id in &app.selection {
        let s = app.doc().find_shape(*id).expect("piece");
        assert_eq!(s.fill, Fill::Solid(Color::rgb8(200, 30, 30)));
    }
    // One word: letters; the first keeps the object's place and id.
    let word = app.selection[0];
    app.select(vec![word]);
    app.break_apart();
    let got = texts(&app);
    assert_eq!(
        got.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(),
        ["o", "n", "e"]
    );
    assert!(app.selection.contains(&word));
    // Undo takes it back in one step.
    app.undo();
    assert!(app.doc().find_shape(word).is_some_and(
        |s| matches!(&s.kind, ShapeKind::Text { spans, .. } if spans_text(spans) == "one")
    ));
    // A single letter stays as it is.
    let one = text(&mut app, Point::new(60.0, 60.0), "x");
    app.select(vec![one]);
    app.break_apart();
    assert_eq!(texts(&app).len(), 1);
}

/// Vertical text broken apart stays vertical, its pieces down its
/// column and its lines (columns) to the left, as they were (#1303).
#[test]
fn break_apart_keeps_vertical_text_in_its_columns() {
    let mut app = App::headless();
    let pieces = |app: &App| -> Vec<(String, Point, bool)> {
        app.selection
            .iter()
            .filter_map(|id| app.doc().find_shape(*id))
            .filter_map(|s| match &s.kind {
                ShapeKind::Text {
                    spans,
                    origin,
                    para,
                    ..
                } => Some((spans_text(spans), *origin, para.vertical)),
                _ => None,
            })
            .collect()
    };
    let id = text(&mut app, Point::new(100.0, 200.0), "one two\nthree");
    app.select(vec![id]);
    app.set_vertical_text(true);
    app.break_apart();
    let got = pieces(&app);
    assert_eq!(
        got.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(),
        ["one two", "three"]
    );
    assert!(got.iter().all(|t| t.2), "the pieces stay vertical: {got:?}");
    // The second line is the next column, to the left, starting as high.
    assert!(got[1].1.x < got[0].1.x - 1.0, "{got:?}");
    assert!((got[1].1.y - got[0].1.y).abs() < 1e-6, "{got:?}");
    // One column: its words one under the other, not side by side.
    let first = app.selection[0];
    app.select(vec![first]);
    app.break_apart();
    let got = pieces(&app);
    assert_eq!(
        got.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(),
        ["one", "two"]
    );
    assert!(got.iter().all(|t| t.2), "{got:?}");
    assert!(got[1].1.y < got[0].1.y - 1.0, "{got:?}");
    assert!((got[1].1.x - got[0].1.x).abs() < 1e-6, "{got:?}");
}

#[test]
fn text_pieces_follow_lines_words_and_characters() {
    use crate::ops::text_pieces;
    assert_eq!(text_pieces("ab cd\nef"), [(0, 5), (6, 8)]);
    assert_eq!(text_pieces("ab  cd"), [(0, 2), (4, 6)]);
    assert_eq!(text_pieces("中文字"), [(0, 1), (1, 2), (2, 3)]);
    assert!(text_pieces("").is_empty());
}

#[test]
fn an_input_method_composes_then_commits_cjk_text() {
    let mut app = App::headless();
    app.start_text(Point::new(30.0, 100.0), None);
    let ctx = crate::theme::ui_context();
    let send = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            app.text_keyboard(ui.ctx());
        });
        out.textures_delta.clear();
    };
    send(
        &mut app,
        vec![egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "zhong".into(),
            active_range_chars: None,
        })],
    );
    assert_eq!(app.ime_preedit, "zhong");
    assert_eq!(app.edit_text(), "", "nothing typed while composing");
    // Keys go to the input method while it composes.
    send(
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    send(
        &mut app,
        vec![egui::Event::Ime(egui::ImeEvent::Commit("中文".into()))],
    );
    assert!(app.ime_preedit.is_empty());
    assert_eq!(app.edit_text(), "中文");
    // The text keeps its letters; their outlines come from a font that
    // has them when the text's own font lacks them.
    let id = app.text_edit.as_ref().expect("editing").shape;
    app.finish_text();
    let s = app.doc().find_shape(id).expect("text").clone();
    if tracedraw_text::fonts()
        .families()
        .iter()
        .any(|f| f.contains("CJK"))
    {
        let r = s.page_path().bounding_box();
        assert!(r.width() > 1.0 && r.height() > 1.0, "{r:?}");
    }
}

#[test]
fn the_canvas_asks_for_the_input_method_while_text_is_typed() {
    let mut app = App::headless();
    app.start_text(Point::new(30.0, 100.0), None);
    let ctx = crate::theme::ui_context();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 900.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let painter = ui.painter().clone();
        crate::canvas::ime_at_caret(
            &app,
            &painter,
            egui::pos2(100.0, 90.0),
            egui::pos2(100.0, 110.0),
        );
    });
    out.textures_delta.clear();
    let ime = out
        .platform_output
        .ime
        .expect("the input method is allowed");
    assert!(ime.cursor_rect.contains(egui::pos2(100.0, 100.0)));
    // The area the system places its candidate window beside is the
    // caret, not the whole canvas.
    assert!(ime.rect.contains(egui::pos2(100.0, 100.0)));
    assert!(
        ime.rect.width() < 5.0 && ime.rect.height() < 25.0,
        "{:?}",
        ime.rect
    );
}

/// Bounds of `ids` together, as they are drawn on the page.
fn drawn_bounds(app: &App, ids: &[ShapeId]) -> Rect {
    ids.iter()
        .filter_map(|id| app.doc().shape_on_page(*id))
        .map(|s| s.visual_bounds())
        .reduce(|a, b| a.union(b))
        .expect("drawn")
}

fn near_rect(a: Rect, b: Rect, tol: f64) -> bool {
    (a.x0 - b.x0).abs() < tol
        && (a.y0 - b.y0).abs() < tol
        && (a.x1 - b.x1).abs() < tol
        && (a.y1 - b.y1).abs() < tol
}

/// Convert to Curves of an enveloped text gives the curve drawn as the
/// text was, its envelope part of it (#647).
#[test]
fn convert_to_curves_bakes_the_envelope_of_text() {
    let mut app = App::headless();
    let id = text(&mut app, Point::new(20.0, 100.0), "ABC");
    app.select(vec![id]);
    apply_arch_envelope(&mut app, id);
    let drawn = drawn_bounds(&app, &[id]);
    app.convert_to_curves();
    let s = app.doc().shape_on_page(id).expect("shape");
    assert!(matches!(s.kind, ShapeKind::Path { .. }), "{:?}", s.kind);
    assert!(s.effects.is_empty(), "{:?}", s.effects);
    assert_eq!(s.fill, Fill::Solid(Color::rgb8(200, 30, 30)));
    assert!(
        near_rect(s.bounds(), drawn, 0.05),
        "{:?} {drawn:?}",
        s.bounds()
    );
}

/// An enveloped text with letters of their own colour keeps the colours:
/// it is drawn as one warped curve a colour, together as warped as the
/// text in one colour is (#912).
#[test]
fn an_envelope_keeps_the_colours_of_the_letters() {
    let mut app = App::headless();
    let id = text(&mut app, Point::new(20.0, 100.0), "ABC");
    let blue = Fill::Solid(Color::rgb8(0, 0, 255));
    let mut kind = app.doc().find_shape(id).expect("text").kind.clone();
    if let ShapeKind::Text { spans, .. } = &mut kind {
        let first = spans[0].clone();
        let mut b = first.clone();
        b.text = "B".into();
        b.fill = Some(blue.clone());
        let mut c = first.clone();
        c.text = "C".into();
        spans.clear();
        spans.push(tracedraw_core::TextSpan {
            text: "A".into(),
            ..first
        });
        spans.push(b);
        spans.push(c);
    }
    app.run(tracedraw_core::Command::SetShapeKind {
        shape: id,
        kind: kind.clone(),
    });
    app.select(vec![id]);
    apply_arch_envelope(&mut app, id);
    let s = app.doc().find_shape(id).expect("text").clone();
    let ev = tracedraw_core::live::evaluate(&s);
    let ShapeKind::Group { children } = &ev.main.kind else {
        panic!("a curve a colour: {:?}", ev.main.kind);
    };
    let fills: Vec<&Fill> = children.iter().map(|c| &c.fill).collect();
    assert_eq!(fills, [&Fill::Solid(Color::rgb8(200, 30, 30)), &blue]);
    assert!(children
        .iter()
        .all(|c| matches!(c.kind, ShapeKind::Path { .. }) && c.effects.is_empty()));
    // The same warp as the text in one colour: the curves together cover
    // what it covers, and the blue "B" sits between the others.
    let mut plain = s.clone();
    if let ShapeKind::Text { spans, .. } = &mut plain.kind {
        spans.iter_mut().for_each(|sp| sp.fill = None);
    }
    let one = tracedraw_core::live::evaluate(&plain).main;
    assert!(matches!(one.kind, ShapeKind::Path { .. }));
    assert!(
        near_rect(ev.main.bounds(), one.bounds(), 1e-6),
        "{:?} {:?}",
        ev.main.bounds(),
        one.bounds()
    );
    let mut b = children[1].clone();
    b.transform_by(ev.main.transform);
    let mut rest = children[0].clone();
    rest.transform_by(ev.main.transform);
    let (bb, rb) = (b.bounds(), rest.bounds());
    assert!(bb.x0 > rb.x0 && bb.x1 < rb.x1, "{bb:?} {rb:?}");
    // The page draws the blue letter.
    let doc = app.doc();
    let pm = tracedraw_render::render_page_image(doc, doc.pages[0].id, 60.0).expect("page");
    let blue_px = pm
        .pixels()
        .iter()
        .filter(|p| p.blue() > 200 && p.red() < 60 && p.green() < 60)
        .count();
    assert!(blue_px > 10, "{blue_px}");
}

/// Break Apart of an enveloped text gives one curve per letter, each
/// warped as the whole text was and keeping its holes (#647); one undo
/// brings the text and its envelope back.
#[test]
fn break_apart_bakes_the_envelope_into_letter_curves() {
    let mut app = App::headless();
    let id = text(&mut app, Point::new(20.0, 100.0), "OBO");
    app.select(vec![id]);
    apply_arch_envelope(&mut app, id);
    let drawn = drawn_bounds(&app, &[id]);
    app.break_apart();
    let pieces = app.selection.clone();
    assert_eq!(pieces.len(), 3, "{pieces:?}");
    assert!(pieces.contains(&id));
    let mut spans = Vec::new();
    for p in &pieces {
        let s = app.doc().shape_on_page(*p).expect("piece");
        let ShapeKind::Path { path, .. } = &s.kind else {
            panic!("a curve: {:?}", s.kind);
        };
        assert!(s.effects.is_empty(), "{:?}", s.effects);
        assert_eq!(s.fill, Fill::Solid(Color::rgb8(200, 30, 30)));
        let parts = tracedraw_core::effects::subpaths(path);
        assert!(parts.len() >= 2, "the holes stay: {}", parts.len());
        spans.push((s.bounds().x0, s.bounds().x1));
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    for w in spans.windows(2) {
        assert!(w[1].0 > w[0].1 - 0.5, "{spans:?}");
    }
    let got = drawn_bounds(&app, &pieces);
    assert!(near_rect(got, drawn, 0.05), "{got:?} {drawn:?}");
    assert_eq!(app.engine.undo_label(), Some("Break Apart"));
    app.undo();
    let s = app.doc().find_shape(id).expect("text");
    assert!(matches!(s.kind, ShapeKind::Text { .. }));
    assert!(s
        .effects
        .iter()
        .any(|e| matches!(e, Effect::Envelope { .. })));
    assert!(app.doc().find_shape(pieces[2]).is_none() || pieces[2] == id);
}

/// The node count of `ids`' curves.
fn node_count(app: &App, ids: &[ShapeId]) -> usize {
    ids.iter()
        .filter_map(|id| app.doc().shape_on_page(*id))
        .map(|s| match &s.kind {
            ShapeKind::Path { path, .. } => tracedraw_core::nodes::nodes(path).len(),
            _ => 0,
        })
        .sum()
}

/// Convert to Curves and Break Apart of an enveloped text give smooth
/// curves with about as many nodes as the text's own outline, not the
/// warp's dense lines, still drawn where the text was (#647).
#[test]
fn baked_envelopes_are_fitted_with_few_curves() {
    let mut app = App::headless();
    let plain = text(&mut app, Point::new(20.0, 100.0), "ABC");
    app.select(vec![plain]);
    app.convert_to_curves();
    let own = node_count(&app, &[plain]);
    assert!(own > 10, "{own}");
    for break_apart in [false, true] {
        let id = text(&mut app, Point::new(20.0, 160.0), "ABC");
        app.select(vec![id]);
        apply_arch_envelope(&mut app, id);
        let drawn = drawn_bounds(&app, &[id]);
        if break_apart {
            app.break_apart();
        } else {
            app.convert_to_curves();
        }
        let pieces = app.selection.clone();
        let n = node_count(&app, &pieces);
        assert!(
            n <= own * 3,
            "break apart {break_apart}: {n} nodes for {own} unwarped"
        );
        let curves = pieces
            .iter()
            .filter_map(|id| app.doc().shape_on_page(*id))
            .flat_map(|s| match &s.kind {
                ShapeKind::Path { path, .. } => path.elements().to_vec(),
                _ => Vec::new(),
            })
            .filter(|e| matches!(e, tracedraw_core::geometry::PathEl::CurveTo(..)))
            .count();
        assert!(curves > 0, "curves, not only lines");
        let got = drawn_bounds(&app, &pieces);
        assert!(near_rect(got, drawn, 0.05), "{got:?} {drawn:?}");
        app.delete_selection();
    }
}

/// Break Apart of one enveloped letter makes it one warped curve with its
/// hole kept; it used to split it into filled parts (#647).
#[test]
fn break_apart_keeps_the_hole_of_a_single_warped_letter() {
    let mut app = App::headless();
    let id = text(&mut app, Point::new(20.0, 100.0), "O");
    app.select(vec![id]);
    apply_arch_envelope(&mut app, id);
    app.break_apart();
    assert_eq!(app.selection, vec![id]);
    let s = app.doc().find_shape(id).expect("piece");
    let ShapeKind::Path { path, .. } = &s.kind else {
        panic!("a curve: {:?}", s.kind);
    };
    assert!(s.effects.is_empty());
    assert!(tracedraw_core::effects::subpaths(path).len() >= 2);
}

/// Several warped texts broken apart at once keep the stacking order:
/// each text's letters stay right above it, under what was above it.
#[test]
fn breaking_several_warped_texts_keeps_the_stacking_order() {
    let mut app = App::headless();
    let low = text(&mut app, Point::new(20.0, 100.0), "ABC");
    let between = app
        .new_shape(ShapeKind::Rect {
            rect: Rect::new(0.0, 0.0, 200.0, 200.0),
            radius: 0.0,
            corners: None,
        })
        .expect("rect");
    let high = text(&mut app, Point::new(20.0, 160.0), "DE");
    for id in [low, high] {
        app.select(vec![id]);
        apply_arch_envelope(&mut app, id);
    }
    app.select(vec![low, high]);
    app.break_apart();
    assert_eq!(app.selection.len(), 5, "{:?}", app.selection);
    let order: Vec<ShapeId> = app
        .doc()
        .pages
        .iter()
        .flat_map(|p| &p.layers)
        .flat_map(|l| &l.shapes)
        .map(|s| s.id)
        .collect();
    let at = |id: ShapeId| order.iter().position(|o| *o == id).expect("placed");
    let rect_at = at(between);
    for id in &app.selection {
        let y = app
            .doc()
            .find_shape(*id)
            .expect("piece")
            .bounds()
            .center()
            .y;
        if y < 130.0 {
            assert!(
                at(*id) < rect_at,
                "a letter of the low text above the rectangle"
            );
        } else {
            assert!(
                at(*id) > rect_at,
                "a letter of the high text under the rectangle"
            );
        }
    }
}

/// How long Convert to Curves takes on long texts, and the drawing's
/// look kept (#800): `cargo test --release -p tracedraw -- --ignored
/// frame_times_converting_long_text --nocapture`. Uses a Chinese font
/// when one is installed.
#[test]
#[ignore]
fn frame_times_converting_long_text() {
    for (font, line) in [
        ("WenQuanYi Zen Hei", "镂空问题汉字转曲线测试中文字体"),
        (
            "DejaVu Sans",
            "The quick brown fox jumps over the lazy dog. ",
        ),
    ] {
        let mut app = App::headless();
        app.text_font = font.into();
        let body: String = (0..40).map(|_| format!("{}\n", line.repeat(4))).collect();
        let id = text(&mut app, Point::new(20.0, 100.0), &body);
        app.select(vec![id]);
        let t = std::time::Instant::now();
        app.convert_to_curves();
        let s = app.doc().shape_on_page(id).expect("shape");
        let n = s.local_path().elements().len();
        eprintln!(
            "{font}: {} characters to curves in {:?}, {n} path elements",
            body.chars().count(),
            t.elapsed()
        );
    }
}

/// Convert to Curves on a paragraph text whose words have colours of
/// their own: a group of curves, one a colour, each with its colour and
/// only its own words; the whole stays one undo step. All came out in the
/// object's fill (#3107).
#[test]
fn multicoloured_paragraph_text_converts_to_curves_in_its_colours() {
    tracedraw_text::install();
    let mut app = App::headless();
    let red = Fill::Solid(Color::rgb8(220, 0, 0));
    let green = Fill::Solid(Color::rgb8(0, 160, 0));
    let blue = Fill::Solid(Color::rgb8(0, 0, 200));
    let mut a = tracedraw_core::TextSpan::new("Red words ", "DejaVu Sans", 24.0);
    a.fill = Some(red.clone());
    let b = tracedraw_core::TextSpan::new("plain ", "DejaVu Sans", 24.0);
    let mut c = tracedraw_core::TextSpan::new("green", "DejaVu Sans", 24.0);
    c.fill = Some(green.clone());
    let id = app.engine.new_shape_id();
    let mut s = tracedraw_core::Shape::new(
        id,
        ShapeKind::Text {
            spans: vec![a, b, c],
            origin: Point::new(20.0, 20.0),
            frame: Some(tracedraw_core::geometry::Size::new(150.0, 80.0)),
            align: tracedraw_core::document::TextAlign::Left,
            para: Default::default(),
            on_path: None,
        },
    );
    s.fill = blue.clone();
    let layer = app.doc().pages[0].layers[0].id;
    app.run(tracedraw_core::Command::AddShape { layer, shape: s });
    let whole = app
        .doc()
        .find_shape(id)
        .expect("text")
        .page_path()
        .bounding_box();
    app.select(vec![id]);
    let rev = app.engine.revision();
    app.convert_to_curves();
    assert_eq!(app.engine.revision(), rev + 1);
    let out = app.doc().find_shape(id).expect("converted").clone();
    let ShapeKind::Group { children } = &out.kind else {
        panic!("a group of curves: {:?}", out.kind);
    };
    let fills: Vec<&Fill> = children.iter().map(|c| &c.fill).collect();
    assert_eq!(fills, vec![&red, &blue, &green]);
    for (i, c) in children.iter().enumerate() {
        assert!(matches!(c.kind, ShapeKind::Path { .. }), "{i}");
        let bb = c.bounds();
        assert!(
            bb.width() > 1.0 && bb.area() < whole.area() * 0.8,
            "{i}: {bb:?}"
        );
    }
    assert!(
        near_rect(out.bounds(), whole, 0.5),
        "{:?} {whole:?}",
        out.bounds()
    );
    // Undo gives the text back.
    app.undo();
    assert!(matches!(
        app.doc().find_shape(id).expect("text").kind,
        ShapeKind::Text { .. }
    ));
}

/// #3763: Break Apart on a text frame gives one artistic text per line
/// as the frame lays it out, drawn where the line was; Combine on texts
/// makes one text again (still text, not curves), lines in reading order.
#[test]
fn break_apart_and_combine_keep_frame_text_as_text() {
    tracedraw_text::install();
    let mut app = App::headless();
    app.start_text(Point::new(20.0, 100.0), Some(tracedraw_core::geometry::Size::new(80.0, 60.0)));
    app.text_insert("first line\nsecond line");
    let id = app.text_edit.as_ref().expect("editing").shape;
    app.finish_text();
    let before = app.doc().find_shape(id).expect("frame").bounds();
    app.select(vec![id]);
    app.break_apart();
    let texts = |app: &App| -> Vec<(String, Point, bool)> {
        app.selection
            .iter()
            .filter_map(|id| app.doc().find_shape(*id))
            .filter_map(|s| match &s.kind {
                ShapeKind::Text { spans, origin, frame, .. } => {
                    Some((spans_text(spans), *origin, frame.is_none()))
                }
                _ => None,
            })
            .collect()
    };
    let got = texts(&app);
    assert_eq!(
        got.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(),
        ["first line", "second line"],
        "{got:?}"
    );
    assert!(got.iter().all(|t| t.2), "artistic text");
    assert!(got[1].1.y < got[0].1.y, "{got:?}");
    // The lines stay where the frame drew them.
    let first = app.doc().find_shape(id).expect("first").bounds();
    assert!((first.x0 - before.x0).abs() < 1.0, "{first:?} {before:?}");
    assert!(first.y1 <= before.y1 + 0.5 && first.y0 >= before.y0 - 0.5);
    // Combine: one text, still text, the lines in order.
    let pieces = app.selection.clone();
    app.combine();
    assert_eq!(app.selection.len(), 1);
    let one = app.doc().find_shape(app.selection[0]).expect("combined");
    assert!(
        matches!(&one.kind, ShapeKind::Text { spans, frame: None, .. } if spans_text(spans) == "first line\nsecond line"),
        "{:?}",
        one.kind
    );
    assert_eq!(pieces.iter().filter(|p| app.doc().find_shape(**p).is_some()).count(), 1);
    // Words on one line join with a space.
    app.break_apart();
    let line = app.selection[0];
    app.select(vec![line]);
    app.break_apart();
    assert_eq!(texts(&app).len(), 2);
    app.combine();
    let joined = app.doc().find_shape(app.selection[0]).expect("joined");
    assert!(
        matches!(&joined.kind, ShapeKind::Text { spans, .. } if spans_text(spans) == "first line"),
        "{:?}",
        joined.kind
    );
    assert_eq!(app.engine.undo_label(), Some("Combine"));
}

/// #5002: lines of text pasted from another program come as one text per
/// line, each placed by its own move rather than by its starting point;
/// Combine makes them one text (not curves), lines in reading order, the
/// top line keeping its place.
#[test]
fn combine_joins_texts_placed_by_their_own_moves() {
    tracedraw_text::install();
    let mut app = App::headless();
    let mut line = |s: &str, at: (f64, f64)| -> ShapeId {
        let id = app
            .new_shape(ShapeKind::Text {
                spans: vec![tracedraw_core::document::TextSpan::new(s, "Sans", 24.0)],
                origin: Point::new(0.0, 0.0),
                frame: None,
                align: Default::default(),
                para: Default::default(),
                on_path: None,
            })
            .expect("text");
        app.run(tracedraw_core::Command::TransformShapes {
            shapes: vec![id],
            transform: tracedraw_core::geometry::Affine::translate(at),
        });
        id
    };
    let second = line("second line", (20.0, 90.0));
    let first = line("first line", (20.0, 100.0));
    let place = app.doc().find_shape(first).expect("first").bounds();
    app.select(vec![second, first]);
    app.combine();
    assert_eq!(app.selection.len(), 1);
    let one = app.doc().find_shape(app.selection[0]).expect("combined");
    assert!(
        matches!(&one.kind, ShapeKind::Text { spans, frame: None, .. } if spans_text(spans) == "first line\nsecond line"),
        "{:?}",
        one.kind
    );
    let b = one.bounds();
    assert!(
        (b.x0 - place.x0).abs() < 0.5 && (b.y1 - place.y1).abs() < 0.5,
        "{b:?} {place:?}"
    );
}

/// #5574: words broken apart, one of them scaled to twice its size; with
/// the option on Combine makes one text of them (the scaled word's
/// letters twice the size), with it off the old way (curves) stays.
#[test]
fn combine_keeps_texts_sized_apart_as_text_with_the_option() {
    let setup = |loose: bool| -> (App, Vec<ShapeId>) {
        let mut app = App::headless();
        app.settings.combine_text_loose = loose;
        let id = text(&mut app, Point::new(20.0, 200.0), "big small");
        app.select(vec![id]);
        app.break_apart();
        let words = app.selection.clone();
        let c = center(&app, words[0]);
        app.run(tracedraw_core::Command::TransformShapes {
            shapes: vec![words[0]],
            transform: tracedraw_core::geometry::Affine::translate(c.to_vec2())
                * tracedraw_core::geometry::Affine::scale(2.0)
                * tracedraw_core::geometry::Affine::translate(-c.to_vec2()),
        });
        (app, words)
    };
    let (mut app, words) = setup(false);
    app.select(words.clone());
    app.combine();
    let one = app.doc().find_shape(app.selection[0]).expect("combined");
    assert!(!matches!(one.kind, ShapeKind::Text { .. }), "off: as before");

    let (mut app, words) = setup(true);
    let size = |app: &App, id: ShapeId| match &app.doc().find_shape(id).expect("t").kind {
        ShapeKind::Text { spans, .. } => spans[0].size_pt,
        _ => 0.0,
    };
    let small = size(&app, words[1]);
    app.select(words.clone());
    app.combine();
    let one = app.doc().find_shape(app.selection[0]).expect("combined").clone();
    let ShapeKind::Text { spans, .. } = &one.kind else {
        panic!("still text: {:?}", one.kind);
    };
    assert_eq!(spans_text(spans), "big small");
    let big = spans.iter().find(|s| s.text.contains("big")).expect("big").size_pt;
    // The word kept its look on the page: twice the small word's size.
    let small_now = spans.iter().find(|s| s.text.contains("small")).expect("small").size_pt;
    assert!((big / small_now - 2.0).abs() < 1e-6, "{big} {small_now} {small}");
}

#[test]
fn text_scale_ratio_takes_only_even_scales() {
    use crate::ops::text_scale_ratio;
    let a = [1.0, 0.0, 0.0, 1.0, 5.0, 5.0];
    assert_eq!(text_scale_ratio(&a, &[2.0, 0.0, 0.0, 2.0, 0.0, 0.0]), Some(2.0));
    assert_eq!(text_scale_ratio(&a, &[2.0, 0.0, 0.0, 1.0, 0.0, 0.0]), None);
    assert_eq!(text_scale_ratio(&a, &[0.0, 1.0, -1.0, 0.0, 0.0, 0.0]), None);
}
