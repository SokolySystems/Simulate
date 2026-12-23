//! Letters that are kept are the letters that would be cut anew.

use indicate_instrument_glyphs::typeface::{FaceTable, Triangle, tessellate_run};

use super::{GlyphCache, Lettering, MOST};

const TOLERANCE: f32 = 0.1;

fn cut(cache: &mut GlyphCache, size: f32, text: &str) -> Vec<Triangle> {
    let mut letters = Lettering {
        faces: &FaceTable::DEFAULT,
        cache,
    };
    let mut triangles = Vec::new();
    letters
        .cut(0, (size, text), TOLERANCE, |t| triangles.push(t))
        .unwrap();
    triangles
}

fn anew(size: f32, text: &str) -> Vec<Triangle> {
    let mut triangles = Vec::new();
    let face = FaceTable::DEFAULT.face(0);
    tessellate_run(&face, size, text, TOLERANCE, |t| triangles.push(t)).unwrap();
    triangles
}

fn assert_same(ours: &[Triangle], theirs: &[Triangle]) {
    assert_eq!(ours.len(), theirs.len());
    for (a, b) in ours.iter().flatten().zip(theirs.iter().flatten()) {
        assert!((a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3);
    }
}

#[test]
fn a_letter_kept_is_the_letter_cut_anew_wherever_it_stands() {
    let mut cache = GlyphCache::default();
    for (size, text) in [
        (20.0, "KDOV"),
        (20.0, "VOKD 1"),
        (14.0, "KDOV"),
        (20.0, "D"),
    ] {
        assert_same(&cut(&mut cache, size, text), &anew(size, text));
    }
}

#[test]
fn letters_of_ever_new_sizes_do_not_pile_up() {
    let mut cache = GlyphCache::default();
    for step in 0..(MOST as u32 + 10) {
        cut(&mut cache, 10.0 + step as f32 * 0.01, "A");
        assert!(cache.glyphs.len() <= MOST);
    }
    assert_same(&cut(&mut cache, 10.0, "A"), &anew(10.0, "A"));
}
