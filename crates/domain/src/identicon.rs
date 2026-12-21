//! Random bot names, and the GitHub-style picture that a name draws.

const ADJECTIVES: [&str; 24] = [
    "Brave", "Calm", "Clever", "Cosmic", "Curious", "Eager", "Gentle", "Golden", "Happy", "Hidden",
    "Jolly", "Lucky", "Mighty", "Nimble", "Quiet", "Rapid", "Silent", "Sly", "Snowy", "Sunny",
    "Swift", "Tiny", "Witty", "Zesty",
];

const ANIMALS: [&str; 24] = [
    "Badger", "Beaver", "Falcon", "Ferret", "Fox", "Gecko", "Heron", "Koala", "Lemur", "Lynx",
    "Marmot", "Moose", "Narwhal", "Ocelot", "Otter", "Owl", "Panda", "Puffin", "Quokka", "Raven",
    "Seal", "Tapir", "Walrus", "Yak",
];

/// A name like "Brave Otter"; the same `seed` gives the same name.
pub fn random_name(seed: u64) -> String {
    let hash = fnv1a(&seed.to_le_bytes());
    let adjective = ADJECTIVES[(hash % 24) as usize];
    let animal = ANIMALS[(hash / 24 % 24) as usize];
    format!("{adjective} {animal}")
}

/// A 5×5 picture that mirrors left to right, as GitHub draws for accounts.
#[derive(Clone, Debug, PartialEq)]
pub struct Identicon {
    /// Rows from the top; `true` cells are filled.
    pub cells: [[bool; 5]; 5],
    /// The color of the filled cells, in degrees.
    pub hue: f32,
}

impl Identicon {
    /// The same name, ignoring case and outer spaces, always draws the same picture.
    pub fn of(name: &str) -> Self {
        let hash = fnv1a(name.trim().to_lowercase().as_bytes());
        let mut cells = [[false; 5]; 5];
        for (row, cells) in cells.iter_mut().enumerate() {
            for column in 0..3 {
                let filled = hash >> (row * 3 + column) & 1 == 1;
                cells[column] = filled;
                cells[4 - column] = filled;
            }
        }
        let hue = (hash >> 32) % 360;
        Self {
            cells,
            hue: hue as f32,
        }
    }
}

/// A hash that stays the same across builds, unlike the standard one.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_an_adjective_and_an_animal() {
        let name = random_name(7);
        assert_eq!(name, random_name(7));
        let (adjective, animal) = name.split_once(' ').unwrap();
        assert!(ADJECTIVES.contains(&adjective) && ANIMALS.contains(&animal));
        let names: std::collections::HashSet<_> = (0..50).map(random_name).collect();
        assert!(names.len() > 30, "{names:?}");
    }

    #[test]
    fn a_name_draws_one_mirrored_picture() {
        let picture = Identicon::of("Brave Otter");
        assert_eq!(picture, Identicon::of("  brave otter "));
        assert_ne!(picture, Identicon::of("Calm Otter"));
        for row in picture.cells {
            assert_eq!(row, [row[4], row[3], row[2], row[1], row[0]]);
        }
        assert!((0.0..360.0).contains(&picture.hue));
    }
}
