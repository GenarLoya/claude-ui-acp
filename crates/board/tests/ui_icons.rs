use std::collections::BTreeSet;

use board::ui::icons::{has_icon, icon_names, icon_path, icon_source, load};

const REQUIRED: &[&str] = &[
    "LockedIcon",
    "UnlockedIcon",
    "handIcon",
    "SelectionIcon",
    "RectangleIcon",
    "DiamondIcon",
    "EllipseIcon",
    "ArrowIcon",
    "LineIcon",
    "FreedrawIcon",
    "TextIcon",
    "stickyNoteToolIcon",
    "EraserIcon",
    "ImageIcon",
    "frameToolIcon",
    "laserPointerToolIcon",
    "bucketFillIcon",
    "EmbedIcon",
    "ZoomInIcon",
    "ZoomOutIcon",
    "UndoIcon",
    "RedoIcon",
    "DotsIcon",
    "TrashIcon",
    "HelpIcon",
    "clipboard",
    "BringForwardIcon",
    "SendBackwardIcon",
    "BringToFrontIcon",
    "SendToBackIcon",
    "DuplicateIcon",
    "GroupIcon",
    "UngroupIcon",
    "LinkIcon",
    "selectAllIcon",
    "copyIcon",
    "cutIcon",
    "eyeIcon",
    "eyeClosedIcon",
    "AlignLeftIcon",
    "CenterHorizontallyIcon",
    "AlignRightIcon",
    "AlignTopIcon",
    "CenterVerticallyIcon",
    "AlignBottomIcon",
    "DistributeHorizontallyIcon",
    "DistributeVerticallyIcon",
    "FillHachureIcon",
    "FillCrossHatchIcon",
    "FillSolidIcon",
    "FillZigZagIcon",
    "StrokeStyleSolidIcon",
    "StrokeStyleDashedIcon",
    "StrokeStyleDottedIcon",
    "StrokeWidthBaseIcon",
    "StrokeWidthBoldIcon",
    "StrokeWidthExtraBoldIcon",
    "SloppinessArchitectIcon",
    "SloppinessArtistIcon",
    "SloppinessCartoonistIcon",
    "EdgeSharpIcon",
    "EdgeRoundIcon",
    "FontFamilyNormalIcon",
    "FontFamilyHeadingIcon",
    "FontFamilyCodeIcon",
    "FontSizeSmallIcon",
    "FontSizeMediumIcon",
    "FontSizeLargeIcon",
    "FontSizeExtraLargeIcon",
    "TextAlignLeftIcon",
    "TextAlignCenterIcon",
    "TextAlignRightIcon",
    "ArrowheadNoneIcon",
    "ArrowheadArrowIcon",
    "ArrowheadTriangleIcon",
    "ArrowheadCircleIcon",
    "ArrowheadDiamondIcon",
    "ArrowheadBarIcon",
    "gridIcon",
    "magnetIcon",
    "zoomAreaIcon",
];

#[test]
fn every_required_icon_is_bundled() {
    let missing: Vec<&str> = REQUIRED
        .iter()
        .copied()
        .filter(|name| !has_icon(name))
        .collect();
    assert!(missing.is_empty(), "missing bundled icons: {missing:?}");
}

#[test]
fn bundled_icons_are_well_formed_svg() {
    let names: Vec<&str> = icon_names().collect();
    assert!(
        names.len() >= 60,
        "expected the full toolbar/panel icon set, found {}",
        names.len()
    );

    for name in names {
        let svg = icon_source(name).expect("name came from the icon table");
        assert!(svg.starts_with("<svg"), "{name} is not an SVG document");
        assert!(
            svg.trim_end().ends_with("</svg>"),
            "{name} is truncated: {}",
            &svg[svg.len().saturating_sub(40)..]
        );
        assert!(svg.contains("viewBox="), "{name} has no viewBox");

        for leak in [
            "strokeWidth=",
            "strokeLinecap=",
            "strokeLinejoin=",
            "clipRule=",
            "{{",
            "<></>",
            "iconFillColor",
            "=currentColor",
            "=none",
            "JSX",
        ] {
            assert!(!svg.contains(leak), "{name} still contains {leak:?}");
        }
    }
}

#[test]
fn icon_names_are_unique() {
    let names: Vec<&str> = icon_names().collect();
    let unique: BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(names.len(), unique.len(), "two icons share a file name");
}

#[test]
fn toolbar_and_chrome_icons_resolve_to_non_trivial_markup() {
    for name in [
        "SelectionIcon",
        "RectangleIcon",
        "DiamondIcon",
        "EllipseIcon",
        "ArrowIcon",
        "LineIcon",
        "FreedrawIcon",
        "TextIcon",
        "stickyNoteToolIcon",
        "EraserIcon",
        "handIcon",
        "LockedIcon",
    ] {
        let svg = icon_source(name).expect(name);
        assert!(
            svg.len() > 150,
            "{name} looks like a stub ({} bytes)",
            svg.len()
        );
        assert!(
            svg.matches("<path").count()
                + svg.matches("<rect").count()
                + svg.matches("<circle").count()
                + svg.matches("<line").count()
                > 0,
            "{name} declares no geometry"
        );
    }
}

#[test]
fn the_app_finds_every_icon_by_its_path() {
    for name in icon_names() {
        let path = icon_path(name);
        assert!(load(&path).is_some_and(|svg| svg.starts_with(b"<svg")));
    }
    // The app has icons of its own under other paths.
    for path in ["board/NotAnIcon.svg", "icons/copyIcon.svg", ""] {
        assert!(load(path).is_none());
    }
}
