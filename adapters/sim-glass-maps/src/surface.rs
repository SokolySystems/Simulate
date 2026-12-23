//! One map's surface in the map engine.

use std::{f64::consts::SQRT_2, time::Duration};

use sim_glass::{Chart, ChartView, MapContent, MapView, Rect, TopDownView};
use sim_maplibre::{
    ConformalMapFrame, InstrumentMapMode, InstrumentMapSpec, InstrumentMapSurface, SharedMapRuntime,
};

use crate::{
    GlassMapError, MapSources, Pacing, camera,
    style::{self, Subject},
};

/// How long a picture goes on changing after its last tile has arrived: names fade in, and
/// fine ground takes the place of coarse over a few frames.
const REFINES_FOR: Duration = Duration::from_millis(700);

/// One map, from the first frame that asked for it.
pub(crate) struct Map {
    surface: InstrumentMapSurface,
    subject: Subject,
    /// Whether its style has the vector tiles.
    vectors: bool,
    /// What was last drawn, unless the picture is of an older style.
    drawn: Option<(MapContent, Rect)>,
    drawn_at: Option<Duration>,
    /// When tiles were last on their way into the picture.
    busy_at: Duration,
    asked_at: Duration,
}

/// What the maps of one [`crate::GlassMaps`] have in common.
#[derive(Clone, Copy)]
pub(crate) struct Common<'a> {
    pub(crate) runtime: &'a SharedMapRuntime,
    pub(crate) sources: &'a MapSources,
    pub(crate) pacing: &'a Pacing,
    /// Physical pixels of a map's picture for each pixel of the unit.
    pub(crate) scale: f64,
    /// Whether the vector tiles can be drawn.
    pub(crate) vectors: bool,
    pub(crate) now: Duration,
}

impl Common<'_> {
    /// Whether a map of `subject` is drawn with vector tiles.
    const fn vectors_of(&self, subject: Subject) -> bool {
        self.vectors && subject.has_vectors()
    }

    /// What a map of `content` shows.
    fn subject(&self, content: &MapContent) -> Subject {
        match content {
            MapContent::TopDown(view) => Subject::Above(view.detail),
            MapContent::Conformal(_) => Subject::Ahead,
            MapContent::Chart(view) => Subject::Chart {
                chart: view.chart,
                night: view.night,
                // Nearer to two pixels a pixel than to one.
                fine: self.scale >= SQRT_2,
            },
        }
    }
}

fn nowhere(id: &str, detail: &'static str) -> GlassMapError {
    GlassMapError::View {
        id: id.to_owned(),
        detail,
    }
}

impl Map {
    /// A map for `view`, with nothing drawn yet.
    pub(crate) fn new(view: &MapView, common: Common<'_>) -> Result<Self, GlassMapError> {
        let engine = |source| GlassMapError::Engine {
            id: view.id.clone(),
            source,
        };
        let subject = common.subject(&view.content);
        let vectors = common.vectors_of(subject);
        let mode = match subject {
            Subject::Above(_) => InstrumentMapMode::Chart2d {
                min_interval: Duration::ZERO,
                labels: common.sources.glyphs.is_some(),
            },
            Subject::Chart { .. } => InstrumentMapMode::Chart2d {
                min_interval: Duration::ZERO,
                labels: false,
            },
            Subject::Ahead => InstrumentMapMode::Conformal3d {
                initial_reference_altitude_m: None,
            },
        };
        let size = camera::picture_size(view.rect, common.scale);
        if size.contains(&0) {
            return Err(nowhere(&view.id, "it has no area"));
        }
        let spec = InstrumentMapSpec {
            id: view.id.clone(),
            style: style::style(subject, common.sources, vectors).map_err(engine)?,
            mode,
            size,
        };
        let mut surface = InstrumentMapSurface::new(common.runtime, spec).map_err(engine)?;
        surface.set_pixel_ratio(common.scale);
        Ok(Self {
            surface,
            subject,
            vectors,
            drawn: None,
            drawn_at: None,
            busy_at: common.now,
            asked_at: common.now,
        })
    }

    pub(crate) const fn surface(&self) -> &InstrumentMapSurface {
        &self.surface
    }

    pub(crate) const fn asked_at(&self) -> Duration {
        self.asked_at
    }

    pub(crate) const fn drawn_at(&self) -> Option<Duration> {
        self.drawn_at
    }

    /// The published chart it shows, if it shows one.
    pub(crate) const fn chart(&self) -> Option<Chart> {
        match self.subject {
            Subject::Chart { chart, .. } => Some(chart),
            Subject::Above(_) | Subject::Ahead => None,
        }
    }

    /// Notes that a frame at `now` asks for `view`; whether this map can draw it.
    pub(crate) fn asked(&mut self, view: &MapView, now: Duration) -> bool {
        self.asked_at = now;
        matches!(
            (&view.content, self.subject),
            (MapContent::TopDown(_), Subject::Above(_))
                | (MapContent::Conformal(_), Subject::Ahead)
                | (MapContent::Chart(_), Subject::Chart { .. })
        )
    }

    /// Whether drawing the same view again would leave the picture as it is.
    pub(crate) fn settled(&self) -> bool {
        self.drawn_at.is_some_and(|at| {
            !self.surface.awaits_tiles() && at.saturating_sub(self.busy_at) >= REFINES_FOR
        })
    }

    /// Brings the picture up to `view`.
    pub(crate) fn draw(&mut self, view: &MapView, common: Common<'_>) -> Result<(), GlassMapError> {
        let id = &view.id;
        let engine = |source| GlassMapError::Engine {
            id: id.clone(),
            source,
        };
        let size = camera::picture_size(view.rect, common.scale);
        let [width, height] = size;
        if size.contains(&0) {
            return Err(nowhere(id, "it has no area"));
        }
        self.restyle(view, common)?;
        self.surface.set_pixel_ratio(common.scale);
        self.surface.resize(width, height).map_err(engine)?;
        let view_drawn = Some((view.content, view.rect));
        if self.surface.awaits_tiles() {
            self.busy_at = common.now;
        }
        let shortest = match view.content {
            MapContent::TopDown(_) | MapContent::Chart(_) => common.pacing.top_down,
            MapContent::Conformal(_) => common.pacing.conformal,
        };
        let early = self
            .drawn_at
            .is_some_and(|at| common.now >= at && common.now.saturating_sub(at) < shortest);
        if self.drawn_at.is_some() && (early || (self.drawn == view_drawn && self.settled())) {
            return Ok(());
        }
        match &view.content {
            MapContent::TopDown(TopDownView { projection, .. })
            | MapContent::Chart(ChartView { projection, .. }) => {
                let camera = camera::above(projection, view.rect)
                    .ok_or_else(|| nowhere(id, "its middle is not a place"))?;
                self.surface
                    .render_chart_if_dirty(common.now, camera, None)
                    .map_err(engine)?;
            }
            MapContent::Conformal(ahead) => {
                self.surface
                    .render_conformal(ConformalMapFrame {
                        timestamp: common.now,
                        stamp: camera::ahead(ahead, view.rect, size).map_err(engine)?,
                        ownship_msl_m: ahead.height_msl_m as f32,
                        runway: None,
                        entities: &[],
                    })
                    .map_err(engine)?;
            }
        }
        self.drawn = view_drawn;
        self.drawn_at = Some(common.now);
        Ok(())
    }

    /// Changes the style when the view shows something else than the last did, or the
    /// vector tiles have become available.
    fn restyle(&mut self, view: &MapView, common: Common<'_>) -> Result<(), GlassMapError> {
        let subject = common.subject(&view.content);
        let vectors = common.vectors_of(subject);
        if subject == self.subject && vectors == self.vectors {
            return Ok(());
        }
        style::style(subject, common.sources, vectors)
            .and_then(|style| self.surface.set_style(style))
            .map_err(|source| GlassMapError::Engine {
                id: view.id.clone(),
                source,
            })?;
        self.subject = subject;
        self.vectors = vectors;
        self.drawn = None;
        self.busy_at = common.now;
        Ok(())
    }
}
