//! The small rules of the apparel DXF reader and writer. Whole files are tested in
//! `tests/dxf_aama.rs`.
use super::*;

#[test]
fn quantity_reads_a_count_or_right_and_left() {
    assert_eq!(Quantity::parse("3"), Some(Quantity { right: 3, left: 0 }));
    assert_eq!(Quantity::parse("1,1"), Some(Quantity { right: 1, left: 1 }));
    assert_eq!(
        Quantity::parse(" 3 , 2 "),
        Some(Quantity { right: 3, left: 2 })
    );
    assert_eq!(Quantity::parse("0,0"), None);
    assert_eq!(Quantity::parse("1,1,1"), None);
    assert_eq!(Quantity::parse("two"), None);
}

#[test]
fn texts_are_key_and_value_whatever_their_case() {
    assert_eq!(
        key_value("Piece Name: Front"),
        Some(("PIECE NAME".into(), "Front"))
    );
    assert_eq!(
        key_value("PIECE  NAME:FRONT"),
        Some(("PIECE NAME".into(), "FRONT"))
    );
    assert_eq!(
        key_value("Grade Rule Table:"),
        Some(("GRADE RULE TABLE".into(), ""))
    );
    assert_eq!(key_value("no key here"), None);
}

#[test]
fn written_text_is_seven_bit_ascii() {
    assert_eq!(write::ascii("Puño · Ñandú — 2×"), "Puno - Nandu - 2x");
    assert_eq!(write::ascii("鞋"), "?");
    assert_eq!(
        template::file_stem("Camisa Oxford, talla M"),
        "camisa-oxford-talla-m"
    );
    assert_eq!(template::file_stem("·"), "patterns");
}

#[test]
fn unicode_escapes_are_read() {
    assert_eq!(read::unescape("Pu\\U+00F1o"), "Puño");
    assert_eq!(read::unescape("bad \\U+ZZZZ"), "bad \\U+ZZZZ");
}

#[test]
fn creation_date_and_time_have_the_style_text_form() {
    let (date, time) = template::now_utc();
    let date: Vec<&str> = date.split('-').collect();
    assert_eq!(date.len(), 3);
    assert_eq!((date[0].len(), date[1].len(), date[2].len()), (2, 2, 4));
    assert_eq!(time.len(), 5);
    assert_eq!(&time[2..3], ":");
}

/// A cut line drawn as separate lines, one of them backwards, closes into one outline.
#[test]
fn boundary_lines_are_chained() {
    let block = |entities: &str| {
        format!(
            "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nP\n70\n0\n10\n0\n20\n0\n{entities}0\nENDBLK\n\
             8\n0\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nTEXT\n8\n1\n10\n0\n20\n0\n40\n5\n1\n\
             Units: METRIC\n0\nINSERT\n8\n1\n2\nP\n10\n0\n20\n0\n0\nENDSEC\n0\nEOF\n"
        )
    };
    let line = |a: (f64, f64), b: (f64, f64)| {
        format!(
            "0\nLINE\n8\n1\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n",
            a.0, a.1, b.0, b.1
        )
    };
    let text = block(
        &[
            line((0., 0.), (100., 0.)),
            line((100., 50.), (100., 0.)),
            line((100., 50.), (0., 50.)),
            line((0., 50.), (0., 0.)),
        ]
        .concat(),
    );
    assert!(is_apparel(&text));
    let file = read(&text, ReadOptions::default()).unwrap();
    assert_eq!(file.pieces.len(), 1);
    let cut = &file.pieces[0].cut;
    assert_eq!(cut.points.len(), 4);
    // No turn points in the file: the corners are found by angle.
    assert!(cut.turns.iter().all(|t| *t));
    assert!(file.issues.is_empty(), "{:?}", file.issues);
}

#[test]
fn block_names_are_short_plain_and_unique() {
    let taken = vec!["FRONT_M".to_string()];
    assert_eq!(write::block_name("Front", "M", &taken), "FRONT_M_2");
    assert_eq!(write::block_name("Espalda baja", "", &[]), "ESPALDA_BAJA");
    assert!(write::block_name(&"x".repeat(80), "XXL", &[]).len() <= 31);
}

/// One square piece block whose texts sit on `text_layer`, inserted once, in millimetres.
fn piece_with_texts(text_layer: u32, texts: &[&str]) -> String {
    let mut entities = String::from(
        "0\nPOLYLINE\n8\n1\n66\n1\n70\n1\n\
         0\nVERTEX\n8\n1\n10\n0\n20\n0\n0\nVERTEX\n8\n1\n10\n100\n20\n0\n\
         0\nVERTEX\n8\n1\n10\n100\n20\n100\n0\nVERTEX\n8\n1\n10\n0\n20\n100\n0\nSEQEND\n8\n1\n",
    );
    for (k, text) in texts.iter().enumerate() {
        entities.push_str(&format!(
            "0\nTEXT\n8\n{text_layer}\n10\n10\n20\n{}\n40\n5\n1\n{text}\n",
            80 - 8 * k
        ));
    }
    format!(
        "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nP\n70\n0\n10\n0\n20\n0\n{entities}0\nENDBLK\n\
         8\n0\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nTEXT\n8\n1\n10\n0\n20\n0\n40\n5\n1\n\
         Units: METRIC\n0\nINSERT\n8\n1\n2\nP\n10\n0\n20\n0\n0\nENDSEC\n0\nEOF\n"
    )
}

/// Keys on the annotation layer are the piece's own texts: a `Piece Name:` there names the
/// piece instead of becoming a note, and only the texts that are no key stay notes.
#[test]
fn piece_keys_on_the_annotation_layer_are_read_as_keys() {
    let text = piece_with_texts(
        layer::ANNOTATION,
        &[
            "Piece Name: Manga",
            "quantity: 1,1",
            "Size Name: S",
            "Category: Forro",
            "Cortar al bies",
        ],
    );
    let file = read(&text, ReadOptions::default()).unwrap();
    let piece = &file.pieces[0];
    assert_eq!(piece.name, "Manga");
    assert_eq!(piece.quantity, Quantity { right: 1, left: 1 });
    assert_eq!(piece.size, "S");
    assert_eq!(piece.category, "Forro");
    assert_eq!(
        piece.material, "Forro",
        "a category alone names the material"
    );
    assert_eq!(piece.annotations, vec!["Cortar al bies".to_string()]);
    assert!(file.issues.is_empty(), "{:?}", file.issues);
}

/// A material and a category are two things: both are kept apart.
#[test]
fn material_and_category_stay_apart() {
    let text = piece_with_texts(
        layer::BOUNDARY,
        &[
            "Piece Name: Cuello",
            "Material: Popelin",
            "Category: Entretela",
        ],
    );
    let piece = &read(&text, ReadOptions::default()).unwrap().pieces[0];
    assert_eq!(piece.material, "Popelin");
    assert_eq!(piece.category, "Entretela");
}

/// Mirror line, drill holes, category and notes go out on their layers and come back.
#[test]
fn workshop_marks_round_trip_through_the_writer() {
    let square = Ring {
        points: vec![
            DVec2::ZERO,
            DVec2::new(0.1, 0.),
            DVec2::new(0.1, 0.2),
            DVec2::new(0., 0.2),
        ],
        turns: vec![true; 4],
    };
    let piece = Piece {
        name: "Delantero".into(),
        quantity: Quantity { right: 1, left: 0 },
        material: "Denim".into(),
        category: "Shell".into(),
        cut: square,
        mirror: Some([DVec2::new(0., 0.), DVec2::new(0., 0.2)]),
        drill_holes: vec![DVec2::new(0.05, 0.05), DVec2::new(0.05, 0.15)],
        annotations: vec!["Wash cold".into(), "Nap up".into()],
        ..Default::default()
    };
    let bytes = write(
        std::slice::from_ref(&piece),
        &WriteOptions {
            units: Units::Millimetres,
            ..Default::default()
        },
    )
    .unwrap();
    let text = String::from_utf8(bytes).unwrap();
    // Each mark on its numbered layer, and both layers declared.
    assert!(text.contains("LINE\n  8\n6\n"));
    assert_eq!(text.matches("POINT\n  8\n13\n").count(), 2);
    assert!(text.contains("LAYER\n  2\n6\n"));
    assert!(text.contains("LAYER\n  2\n13\n"));
    assert!(text.contains("  8\n15\n 10\n"));
    let file = read(&text, ReadOptions::default()).unwrap();
    assert!(file.issues.is_empty(), "{:?}", file.issues);
    let back = &file.pieces[0];
    assert_eq!(back.name, "Delantero");
    assert_eq!(back.category, "Shell");
    assert_eq!(back.material, "Denim");
    assert_eq!(back.annotations, piece.annotations);
    let [a, b] = back.mirror.expect("mirror line");
    assert!(a.distance(DVec2::ZERO) < 1e-8 && b.distance(DVec2::new(0., 0.2)) < 1e-8);
    assert_eq!(back.drill_holes.len(), 2);
    for (x, y) in piece.drill_holes.iter().zip(&back.drill_holes) {
        assert!(x.distance(*y) < 1e-8, "{x} became {y}");
    }
}

/// Without a mirror line or drill holes, the layer table is what it always was.
#[test]
fn optional_layers_are_declared_only_when_used() {
    let piece = Piece {
        name: "P".into(),
        cut: Ring {
            points: vec![DVec2::ZERO, DVec2::new(0.1, 0.), DVec2::new(0., 0.1)],
            turns: vec![true; 3],
        },
        ..Default::default()
    };
    let text = String::from_utf8(write(&[piece], &WriteOptions::default()).unwrap()).unwrap();
    assert!(!text.contains("LAYER\n  2\n6\n"));
    assert!(!text.contains("LAYER\n  2\n13\n"));
    assert!(!text.contains("Category:"));
}
