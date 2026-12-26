//! The installed layer is a separate, verified asset. No shared dial layout
//! may allocate the three slots used by the paired instruments.

use sim_core::InstrumentNeedles;
use sim_pack::{builtin_c172s_package, builtin_p38g_package, builtin_wp3d_package};

#[test]
fn conventional_layer_and_auxiliary_channels_are_reserved() -> Result<(), Box<dyn std::error::Error>>
{
    let early = builtin_c172s_package()?;
    for layer in [
        "usd/n172sp_panel.usdc",
        "usd/n642sp_panel.usdc",
        "usd/c172s_parked.usdc",
    ] {
        assert!(
            early
                .asset(layer)
                .is_some_and(|data| data.starts_with(b"PXR-USDC")),
            "{layer}"
        );
    }
    assert_ne!(
        early.asset("usd/n172sp_panel.usdc"),
        early.asset("usd/n642sp_panel.usdc")
    );
    for aircraft in [early, builtin_p38g_package()?, builtin_wp3d_package()?] {
        let pack = aircraft.instrument_pack().ok_or("missing layout")?;
        assert!(pack.layout.len() <= 29);
    }
    for (hand, channel) in [116, 117, 118, 119].into_iter().enumerate() {
        assert_eq!(InstrumentNeedles::channel(29, hand), Some(channel));
    }
    Ok(())
}
