//! Prints the app's icon as SVG: the picture that a bot with the app's name has.
//!
//! `cargo run -p domain --example app_icon > crates/app/assets/icon/claude-ui.svg`

use domain::identicon::Identicon;

fn main() {
    let name = std::env::args().nth(1).unwrap_or("Claude UI".into());
    let picture = Identicon::of(&name);
    // 5 cells and a cell of margin on each side, as in the app.
    println!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 7 7">"#
    );
    println!(r##"  <rect width="7" height="7" rx="1.2" fill="#f0f0f0"/>"##);
    // One path, so that no seams show between the cells.
    let mut path = String::new();
    for (y, row) in picture.cells.iter().enumerate() {
        for (x, _) in row.iter().enumerate().filter(|(_, filled)| **filled) {
            path += &format!("M{} {}h1v1h-1z", x + 1, y + 1);
        }
    }
    let hue = picture.hue;
    println!(r#"  <path fill="hsl({hue}, 55%, 50%)" shape-rendering="crispEdges" d="{path}"/>"#);
    println!("</svg>");
}
