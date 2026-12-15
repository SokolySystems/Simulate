use super::*;

#[test]
fn native_defaults_borrow_the_exact_procedural_texels() {
    for (packed, reference) in [
        (
            base_field(),
            synthesis::generate_base_3d_rgba8(BASE_NOISE_SIZE),
        ),
        (
            detail_field(),
            synthesis::generate_detail_3d_rgba8(DETAIL_NOISE_SIZE),
        ),
        (
            default_weather(),
            synthesis::generate_weather_2d_rgba8(WEATHER_TEX_SIZE),
        ),
    ] {
        assert!(matches!(packed, Cow::Borrowed(_)));
        assert_eq!(packed.len(), reference.len());
        assert_eq!(
            packed.iter().zip(&reference).position(|(a, b)| a != b),
            None
        );
    }
}
