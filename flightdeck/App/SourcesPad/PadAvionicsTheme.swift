import SwiftUI
import UIKit
import FlightDeckKit

extension AvionicsRgb {
    /// SwiftUI sRGB color matching this exact `brand.toml [ui.*]` token.
    var swiftUIColor: Color {
        Color(.sRGB, red: redUnit, green: greenUnit, blue: blueUnit, opacity: 1.0)
    }

    /// UIKit sRGB color matching this exact `brand.toml [ui.*]` token.
    var uiColor: UIColor {
        UIColor(red: CGFloat(redUnit), green: CGFloat(greenUnit), blue: CGFloat(blueUnit), alpha: 1.0)
    }
}

/// Single-source-of-truth iPadOS EFB & `Sokoly` GCS human-factors theme backed by `AvionicsColorSystem`
/// (`14 CFR § 25.1322`, `FAA AC 25-11B §5.4`, `DOT/FAA/AM-06/15 & AM-07/24`, `Sokoly PRODUCT-UI.md`).
enum PadTheme {
    // MARK: - Neutral Dark Cockpit Surfaces (`[ui.neutral]`)

    /// Floating cockpit bar & modal chrome (`#0B0D11`).
    static let background = AvionicsColorSystem.background.swiftUIColor
    static let uiBackground = AvionicsColorSystem.background.uiColor

    /// Raised card, input well, & row surface (`#16191F`).
    static let surface = AvionicsColorSystem.surface.swiftUIColor
    static let uiSurface = AvionicsColorSystem.surface.uiColor

    /// Interactive button, neutral route chip, & unselected pill fill (`#262B33`).
    static let control = AvionicsColorSystem.control.swiftUIColor
    static let uiControl = AvionicsColorSystem.control.uiColor

    /// `1 pt` structural rule & border stroke (`#30363F`).
    static let separator = AvionicsColorSystem.separator.swiftUIColor
    static let uiSeparator = AvionicsColorSystem.separator.uiColor

    // MARK: - Neutral Ink (`[ui.neutral]`)

    /// Nominal measured & computed flight values (`GS`, `ALT`, `TRK`, `DIST`, `ETE`, `FUEL`, `#ECF0F3`, `16.97:1`).
    static let value = AvionicsColorSystem.value.swiftUIColor
    static let uiValue = AvionicsColorSystem.value.uiColor

    /// Field headers, units, nominal `SIM`/`OBS` status, & published `MEA`/`V3` metadata (`#8A94A0`, `6.32:1`).
    static let label = AvionicsColorSystem.label.swiftUIColor
    static let uiLabel = AvionicsColorSystem.label.uiColor

    /// Unavailable controls & sequenced (`past_leg`) route waypoints (`#68707C`).
    static let disabled = AvionicsColorSystem.disabled.swiftUIColor
    static let uiDisabled = AvionicsColorSystem.disabled.uiColor

    // MARK: - 5 Chromatic Operational State Tokens (`[ui.state]`)

    /// Calm Apple/aviation sky-blue accent for Liquid Glass UI chrome, selections, and toggles (`#3B9EFF`).
    static let accent = Color(.sRGB, red: 0.23, green: 0.62, blue: 1.00, opacity: 1.0)
    static let uiAccent = UIColor(red: 0.23, green: 0.62, blue: 1.00, alpha: 1.0)

    /// Operator-selected / armed target, `Next` waypoint, planned legs, selected tab/runway/plate (`#00FFFF`).
    static let commanded = AvionicsColorSystem.commanded.swiftUIColor
    static let uiCommanded = AvionicsColorSystem.commanded.uiColor

    /// Active GPS fly-to `TO` waypoint (`▸`), active route leg, active bearing, `Direct-To` (`#E850E8`).
    static let plan = AvionicsColorSystem.plan.swiftUIColor
    static let uiPlan = AvionicsColorSystem.plan.uiColor

    /// Confirmed automation mode, active GCS `LEASE`, live receiver link, `VALID` AIRAC pack (`#48CE88`).
    static let active = AvionicsColorSystem.active.swiftUIColor
    static let uiActive = AvionicsColorSystem.active.uiColor

    /// Caution / degraded / waiting link, `ARM` telegraph, `Track Up` / `ALIGN` / non-Earth notice (`#FFB020`).
    static let caution = AvionicsColorSystem.caution.swiftUIColor
    static let uiCaution = AvionicsColorSystem.caution.uiColor

    /// Warning / `EXPIRED · INVALID` navdata or chart, lost link, prohibited airspace (`#FF453A`).
    static let warning = AvionicsColorSystem.warning.swiftUIColor
    static let uiWarning = AvionicsColorSystem.warning.uiColor
}

extension View {
    /// Applies high-contrast dark cockpit floating chrome (`#0B0D11` @ `94%` over white paper charts & dark globe).
    func cockpitFloatingChrome(cornerRadius: CGFloat, borderTint: Color = PadTheme.separator) -> some View {
        self
            .background {
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .fill(PadTheme.background.opacity(0.94))
                    .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
            }
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .strokeBorder(borderTint, lineWidth: 1)
            )
            .shadow(color: .black.opacity(0.38), radius: 12, y: 5)
            .environment(\.colorScheme, .dark)
    }

    /// Applies high-contrast dark cockpit capsule chrome (`#0B0D11` @ `94%`).
    func cockpitFloatingCapsule(borderTint: Color = PadTheme.separator) -> some View {
        self
            .background {
                Capsule()
                    .fill(PadTheme.background.opacity(0.94))
                    .background(.ultraThinMaterial, in: Capsule())
            }
            .overlay(Capsule().strokeBorder(borderTint, lineWidth: 1))
            .shadow(color: .black.opacity(0.36), radius: 10, y: 4)
            .environment(\.colorScheme, .dark)
    }

    /// Applies raised cockpit card styling (`#16191F` fill + `1 pt` `#30363F` rule).
    func cockpitRaisedCard(cornerRadius: CGFloat = 14) -> some View {
        self
            .background(PadTheme.surface, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .strokeBorder(PadTheme.separator, lineWidth: 1)
            )
    }

    @ViewBuilder
    func padLiquidGlassCapsule(tint: Color? = nil, interactive: Bool = true) -> some View {
        let darkFill = PadTheme.background.opacity(0.86)
        if #available(iOS 26.0, *) {
            let base: Glass = if let tint {
                Glass.regular.tint(tint)
            } else {
                Glass.regular.tint(PadTheme.background.opacity(0.76))
            }
            self
                .background(darkFill, in: Capsule())
                .glassEffect(interactive ? base.interactive() : base, in: .capsule)
                .overlay(
                    Capsule()
                        .strokeBorder(PadTheme.separator.opacity(0.9), lineWidth: 0.75)
                )
                .environment(\.colorScheme, .dark)
        } else {
            self
                .background(darkFill, in: Capsule())
                .background(.ultraThinMaterial, in: Capsule())
                .overlay {
                    if let tint {
                        Capsule().fill(tint.opacity(0.20))
                    }
                }
                .overlay(
                    Capsule()
                        .strokeBorder(PadTheme.separator, lineWidth: 0.75)
                )
                .environment(\.colorScheme, .dark)
        }
    }

    @ViewBuilder
    func padLiquidGlassRounded(cornerRadius: CGFloat = 20, interactive: Bool = false) -> some View {
        if #available(iOS 26.0, *) {
            self.glassEffect(
                interactive ? Glass.regular.interactive() : Glass.regular,
                in: .rect(cornerRadius: cornerRadius, style: .continuous)
            )
        } else {
            self
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                        .strokeBorder(Color.primary.opacity(0.12), lineWidth: 0.6)
                )
        }
    }

    @ViewBuilder
    func padGlassPillButtonStyle() -> some View {
        if #available(iOS 26.0, *) {
            self
                .buttonStyle(.glass)
                .buttonBorderShape(.capsule)
                .background(PadTheme.background.opacity(0.86), in: Capsule())
                .overlay(Capsule().strokeBorder(PadTheme.separator.opacity(0.9), lineWidth: 0.75))
                .environment(\.colorScheme, .dark)
        } else {
            self
                .buttonStyle(.bordered)
                .buttonBorderShape(.capsule)
                .background(PadTheme.background.opacity(0.88), in: Capsule())
                .overlay(Capsule().strokeBorder(PadTheme.separator.opacity(0.9), lineWidth: 0.75))
                .environment(\.colorScheme, .dark)
        }
    }

    @ViewBuilder
    func padGlassCircleButtonStyle() -> some View {
        if #available(iOS 26.0, *) {
            self
                .buttonStyle(.glass)
                .buttonBorderShape(.circle)
        } else {
            self
                .buttonStyle(.bordered)
                .buttonBorderShape(.circle)
        }
    }

    @ViewBuilder
    func padGlassProminentPillButtonStyle(tint: Color = PadFplPalette.plannedRoute) -> some View {
        if #available(iOS 26.0, *) {
            self
                .buttonStyle(.glassProminent)
                .buttonBorderShape(.capsule)
                .tint(tint)
        } else {
            self
                .buttonStyle(.borderedProminent)
                .buttonBorderShape(.capsule)
                .tint(tint)
        }
    }

    /// Adaptive smoked Liquid Glass capsule over live map/chart imagery, keeping controls crisp
    /// on bright yellow VFR Sectionals, white IFR charts, and dark Aero/Satellite basemaps.
    @ViewBuilder
    func padClearGlassCapsule(interactive: Bool = true) -> some View {
        let smokeTint = Color(.sRGB, red: 0.07, green: 0.09, blue: 0.12, opacity: 0.58)
        if #available(iOS 26.0, *) {
            let base = Glass.regular.tint(smokeTint)
            self
                .glassEffect(interactive ? base.interactive() : base, in: .capsule)
                .overlay(Capsule().strokeBorder(Color.white.opacity(0.18), lineWidth: 0.5))
                .shadow(color: .black.opacity(0.28), radius: 8, y: 2)
                .environment(\.colorScheme, .dark)
        } else {
            self.cockpitFloatingCapsule()
        }
    }

    /// Adaptive smoked Liquid Glass circle for standalone floating map controls (`Layers`, `2D`, `CompassRose`).
    @ViewBuilder
    func padClearGlassCircle(interactive: Bool = true) -> some View {
        let smokeTint = Color(.sRGB, red: 0.07, green: 0.09, blue: 0.12, opacity: 0.58)
        if #available(iOS 26.0, *) {
            let base = Glass.regular.tint(smokeTint)
            self
                .glassEffect(interactive ? base.interactive() : base, in: .circle)
                .overlay(Circle().strokeBorder(Color.white.opacity(0.18), lineWidth: 0.5))
                .shadow(color: .black.opacity(0.28), radius: 8, y: 2)
                .environment(\.colorScheme, .dark)
        } else {
            self
                .background(PadTheme.background.opacity(0.92), in: Circle())
                .background(.ultraThinMaterial, in: Circle())
                .overlay(Circle().strokeBorder(PadTheme.separator, lineWidth: 1))
                .shadow(color: .black.opacity(0.36), radius: 8, y: 3)
                .environment(\.colorScheme, .dark)
        }
    }

    /// Adaptive smoked Liquid Glass rounded stack for vertical floating control pills over SVS/map.
    @ViewBuilder
    func padClearGlassRounded(cornerRadius: CGFloat = 20, interactive: Bool = true) -> some View {
        let smokeTint = Color(.sRGB, red: 0.07, green: 0.09, blue: 0.12, opacity: 0.58)
        if #available(iOS 26.0, *) {
            let base = Glass.regular.tint(smokeTint)
            self
                .glassEffect(
                    interactive ? base.interactive() : base,
                    in: .rect(cornerRadius: cornerRadius, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                        .strokeBorder(Color.white.opacity(0.18), lineWidth: 0.5)
                )
                .shadow(color: .black.opacity(0.28), radius: 8, y: 2)
                .environment(\.colorScheme, .dark)
        } else {
            self.cockpitFloatingChrome(cornerRadius: cornerRadius)
        }
    }

    /// Applies smoked regular Liquid Glass card surface only when `active` is true (never double-layering inside sheets).
    @ViewBuilder
    func padGlassPanelSurface(cornerRadius: CGFloat = 18, active: Bool = true) -> some View {
        if active {
            let panelTint = Color(.sRGB, red: 0.08, green: 0.10, blue: 0.13, opacity: 0.72)
            if #available(iOS 26.0, *) {
                self
                    .glassEffect(
                        Glass.regular.tint(panelTint),
                        in: .rect(cornerRadius: cornerRadius, style: .continuous)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                            .strokeBorder(Color.white.opacity(0.16), lineWidth: 0.5)
                    )
                    .shadow(color: .black.opacity(0.32), radius: 14, y: 6)
                    .environment(\.colorScheme, .dark)
            } else {
                self.cockpitFloatingChrome(cornerRadius: cornerRadius)
            }
        } else {
            self
        }
    }

    /// Translucent grouped container row inside Liquid Glass popovers (no heavy opaque `#16191F` card nesting).
    func padGlassGroupedSurface(cornerRadius: CGFloat = 11, selected: Bool = false, tint: Color = PadTheme.accent) -> some View {
        self
            .background(
                selected ? tint.opacity(0.18) : Color.white.opacity(0.055),
                in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .strokeBorder(selected ? tint.opacity(0.80) : Color.white.opacity(0.10), lineWidth: 0.6)
            )
    }

    /// Associates a Liquid Glass identity for smooth container morphing on iOS 26+.
    @ViewBuilder
    func padGlassEffectID(_ id: String, in namespace: Namespace.ID) -> some View {
        if #available(iOS 26.0, *) {
            self.glassEffectID(id, in: namespace)
        } else {
            self
        }
    }

    /// Applies `.glassEffectTransition(.matchedGeometry)` on iOS 26+ when controls appear or collapse.
    @ViewBuilder
    func padGlassMatchedGeometryTransition() -> some View {
        if #available(iOS 26.0, *) {
            self.glassEffectTransition(.matchedGeometry)
        } else {
            self
        }
    }

    /// Pure Apple Maps-style Liquid Glass circle on iOS 26+ (`Glass.regular` without muddy tints,
    /// outer strokes, or outer shadows that disrupt `GlassEffectContainer` morphing).
    @ViewBuilder
    func padAppleMapGlassCircle(
        id: String,
        in namespace: Namespace.ID,
        colorScheme: ColorScheme,
        interactive: Bool = true
    ) -> some View {
        if #available(iOS 26.0, *) {
            let glass: Glass = interactive ? .regular.interactive() : .regular
            self
                .glassEffect(glass, in: .circle)
                .glassEffectID(id, in: namespace)
                .glassEffectTransition(.matchedGeometry)
                .environment(\.colorScheme, colorScheme)
        } else {
            self
                .background(.regularMaterial, in: Circle())
                .environment(\.colorScheme, colorScheme)
        }
    }

    /// Circular glass close button chrome matching `Pilotage` floating panels.
    @ViewBuilder
    func padGlassCloseButtonStyle() -> some View {
        if #available(iOS 26.0, *) {
            self
                .buttonStyle(.glass)
                .buttonBorderShape(.circle)
                .controlSize(.small)
                .foregroundStyle(.secondary)
        } else {
            self
                .buttonStyle(.plain)
                .foregroundStyle(PadTheme.label)
        }
    }

    func padSheetSectionSurface(cornerRadius: CGFloat = 16) -> some View {
        self
            .background(
                PadTheme.surface.opacity(0.96),
                in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .strokeBorder(PadTheme.separator.opacity(0.9), lineWidth: 1)
            )
    }

    func padInteractiveFplSheetPresentation() -> some View {
        self
            .presentationDetents([.height(400), .large])
            .presentationBackgroundInteraction(.enabled(upThrough: .height(400)))
            .presentationBackground(PadTheme.background.opacity(0.95))
            .presentationDragIndicator(.visible)
            .preferredColorScheme(.dark)
    }
}

/// Unified FAA Human-Factors & `Sokoly` semantic color system for iPad FPL bar, sheet, chips, and hold cards.
enum PadFplPalette {
    /// Active GPS `TO` waypoint & active leg (FAA Avionics Magenta `#E850E8`).
    static let activeLeg = PadTheme.plan
    static let uiActiveLeg = PadTheme.uiPlan

    /// Operator-selected / commanded / armed route & airport identity token (FAA Cyan `#00FFFF`).
    static let plannedRoute = PadTheme.commanded
    static let uiPlannedRoute = PadTheme.uiCommanded

    /// Nominal planned enroute / terminal fixes & waypoints (Quiet Dark Cockpit White `#ECF0F3`).
    static let waypoint = PadTheme.value
    static let uiWaypoint = PadTheme.uiValue

    /// Sequenced / passed legs & waypoints (Muted Slate `#68707C` — never Amber/Orange).
    static let pastLeg = PadTheme.disabled
    static let uiPastLeg = PadTheme.uiDisabled

    /// Caution / degraded / waiting status, tailwind/procedure advisory (FAA Amber `#FFB020`).
    static let caution = PadTheme.caution
    static let uiCaution = PadTheme.uiCaution

    /// Confirmed mode / live link / assigned constraint (FAA Green `#48CE88`).
    static let confirmed = PadTheme.active
    static let uiConfirmed = PadTheme.uiActive

    /// Warning / invalid navdata / destructive action (FAA Red `#FF453A`).
    static let destructive = PadTheme.warning
    static let uiDestructive = PadTheme.uiWarning

    /// High-contrast dark cockpit input well & recessed control surface (`#262B33` / `#16191F`).
    static let surfaceWell = PadTheme.control
    static let uiSurfaceWell = PadTheme.uiControl
    static let uiTertiaryWell = PadTheme.uiSurface
}

/// Hosts grouped Liquid Glass controls on iOS 26+ while rendering cleanly on earlier iPadOS versions.
struct PadGlassContainer<Content: View>: View {
    var spacing: CGFloat = 10
    @ViewBuilder let content: () -> Content

    var body: some View {
        if #available(iOS 26.0, *) {
            GlassEffectContainer(spacing: spacing) {
                content()
            }
        } else {
            content()
        }
    }
}
