//! The pictures of a girl and a boy dressed for the weather, one for each
//! name that [`crate::clothes::figure`] gives. They are here and not in the
//! apps, so that every platform has the same ones.

macro_rules! pictures {
    ($($name:literal)*) => {
        &[$(($name, include_bytes!(concat!("../figures/", $name, ".webp")))),*]
    };
}

static PICTURES: &[(&str, &[u8])] = pictures![
    "hot" "hot-sunglasses" "hot-umbrella" "hot-umbrella-sunglasses"
    "warm" "warm-sunglasses" "warm-umbrella" "warm-umbrella-sunglasses"
    "mild" "mild-sunglasses" "mild-umbrella" "mild-umbrella-sunglasses"
    "cool" "cool-sunglasses" "cool-umbrella" "cool-umbrella-sunglasses"
    "chilly" "chilly-sunglasses" "chilly-umbrella" "chilly-umbrella-sunglasses"
    "cold" "cold-sunglasses" "cold-umbrella" "cold-umbrella-sunglasses"
    "freezing" "freezing-sunglasses" "freezing-umbrella" "freezing-umbrella-sunglasses"
    "raincoat" "raincoat-sunglasses"
];

/// The WebP file of a picture.
pub fn picture(name: &str) -> Option<&'static [u8]> {
    PICTURES.iter().find(|(n, _)| *n == name).map(|(_, p)| *p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pictures_are_webp_and_none_is_there_twice() {
        for (i, (name, bytes)) in PICTURES.iter().enumerate() {
            assert!(
                bytes.starts_with(b"RIFF") && bytes[8..].starts_with(b"WEBP"),
                "{name}"
            );
            assert!(
                PICTURES[..i].iter().all(|(n, b)| n != name && b != bytes),
                "{name}"
            );
        }
        assert!(picture("../hot").is_none());
    }
}
