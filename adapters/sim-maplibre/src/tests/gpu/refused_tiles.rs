//! A map that stands still asks again for a tile that its server refused at first.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use maplibre::io::{
    resource_loader::SharedLoader,
    source_client::{HttpClient, SourceFetchError},
};

use super::{instrument_maps, try_host_gpu};
use crate::{
    AvionicsMapSet, ChartFrameOutcome, CockpitDeviceTier, GlobePickerSurface, InstrumentMapSurface,
    SharedMapRuntime,
};

const CHART: &str = "mfd_nav_chart";
const FRAME: Duration = Duration::from_millis(67);
/// Longer than the pause after a few refusals, on a slow machine too.
const PATIENCE: Duration = Duration::from_secs(60);

/// Answers 503 for every picture while `refusing`, and one even picture afterwards.
#[derive(Clone)]
struct BusyServer {
    picture: Arc<[u8]>,
    refusing: Arc<AtomicBool>,
    refused: Arc<AtomicUsize>,
    served: Arc<AtomicUsize>,
}

impl BusyServer {
    fn new() -> Self {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(16, 16, image::Rgb([128, 40, 0]))
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("png");
        Self {
            picture: png.into_inner().into(),
            refusing: Arc::new(AtomicBool::new(true)),
            refused: Arc::default(),
            served: Arc::default(),
        }
    }

    fn runtime(&self) -> Option<SharedMapRuntime> {
        let runtime = SharedMapRuntime::new(
            try_host_gpu()?,
            CockpitDeviceTier::Desktop,
            wgpu::TextureFormat::Rgba8Unorm,
            Some(SharedLoader::new(self.clone())),
        );
        Some(runtime.expect("runtime"))
    }

    fn recover(&self) {
        self.refusing.store(false, Ordering::SeqCst);
    }

    fn refused(&self) -> usize {
        self.refused.load(Ordering::SeqCst)
    }

    fn served(&self) -> usize {
        self.served.load(Ordering::SeqCst)
    }
}

#[async_trait::async_trait]
impl HttpClient for BusyServer {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, SourceFetchError> {
        if !url.ends_with(".png") && !url.ends_with(".jpg") && !url.contains("/tile/") {
            return Err(SourceFetchError::not_found(url));
        }
        if self.refusing.load(Ordering::SeqCst) {
            self.refused.fetch_add(1, Ordering::SeqCst);
            let busy = std::io::Error::other("busy");
            return Err(SourceFetchError::http_response(url, 503, busy));
        }
        self.served.fetch_add(1, Ordering::SeqCst);
        Ok(self.picture.to_vec())
    }
}

/// Gives `draw_if_ready` its turn until `done`, as a host does on every pass of its loop.
/// `draw_if_ready` says whether it drew a frame, and `done` is told.
fn poll(what: &str, mut draw_if_ready: impl FnMut() -> bool, mut done: impl FnMut(bool) -> bool) {
    let start = Instant::now();
    while !done(draw_if_ready()) {
        assert!(start.elapsed() < PATIENCE, "gave up waiting: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Whether the map drew nothing for a while after the server had refused a tile.
fn at_rest(server: &BusyServer) -> impl FnMut(bool) -> bool {
    let mut quiet = 0;
    move |drew| {
        quiet = if drew { 0 } else { quiet + 1 };
        quiet >= 50 && server.refused() > 0
    }
}

#[test]
fn a_still_chart_asks_again_when_its_time_comes() {
    let server = BusyServer::new();
    let Some(runtime) = server.runtime() else {
        return;
    };
    let spec = instrument_maps::chart_spec(CHART, [100, 100]);
    let mut maps = AvionicsMapSet::new(&runtime, vec![spec]).expect("set");
    let chart = maps.get_mut(CHART).expect("chart");
    let mut at = FRAME;
    let draw = |chart: &mut InstrumentMapSurface, at: &mut Duration| {
        let drawn = chart
            .render_chart_if_dirty(*at, instrument_maps::camera(), None)
            .expect("frame");
        let drew = drawn == ChartFrameOutcome::Rendered;
        if drew {
            *at += FRAME;
        }
        drew
    };
    poll("a rest", || draw(chart, &mut at), at_rest(&server));
    assert_eq!(server.served(), 0);
    let pause = chart.next_retry_delay(at).expect("a refused tile waits");
    assert!(pause > Duration::ZERO);

    server.recover();
    at += pause;
    assert!(!chart.has_ready_work(), "nothing else asks for a frame");
    assert!(chart.has_ready_work_at(at));
    let answered = |_| server.served() > 0;
    poll("the chart's tile", || draw(chart, &mut at), answered);
}

#[test]
fn a_still_globe_asks_again_by_itself() {
    let server = BusyServer::new();
    let Some(runtime) = server.runtime() else {
        return;
    };
    let mut globe = GlobePickerSurface::new(&runtime, [160, 120], true).expect("picker");
    let mut draw = || {
        let ready = globe.has_ready_work();
        if ready {
            assert!(globe.render().expect("frame").is_some());
        }
        ready
    };
    poll("a rest", &mut draw, at_rest(&server));
    server.recover();
    poll("the globe's tile", &mut draw, |_| server.served() > 0);
}
