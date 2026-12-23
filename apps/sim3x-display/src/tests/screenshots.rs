//! Pictures of the screen, from the key that is held to the file.

use sim_glass::TouchPhase;
use sim_render::HeadlessGpu;
use sim3x::face::SCREEN;
use sim3x_avionics::Command;
use sim3x_avionics::command::Setting;
use sim3x_avionics::demo::Flier;
use sim3x_panel::{CrewAction, GlassSize, Panel};

use crate::screenshot::{pixels_blocking, serve_blocking};

const WINDOW: [u32; 2] = [1_360, 1_060];
/// The `MENU` key on the face.
const MENU: [f32; 2] = [930.0, 992.0];

struct Cockpit {
    gpu: HeadlessGpu,
    panel: Panel,
    flier: Flier,
}

impl Cockpit {
    fn new() -> Self {
        let gpu = pollster::block_on(HeadlessGpu::new()).unwrap();
        let mut panel = pollster::block_on(Panel::new(&gpu.device)).unwrap();
        panel.set_size(GlassSize::Whole);
        panel.stand_in(WINDOW, [0.0; 4]);
        panel.pass_startup();
        let flier = Flier::touring();
        let mut cockpit = Self { gpu, panel, flier };
        cockpit.draw();
        cockpit
    }

    fn draw(&mut self) {
        let gpu = (&self.gpu.device, &self.gpu.queue);
        self.panel.draw(gpu, (&self.flier.suite, &self.flier.world));
        assert_eq!(self.panel.failure(), None);
    }

    /// The screen as it is.
    fn seen(&self) -> Vec<u8> {
        let (screen, size) = self.panel.screen();
        pixels_blocking((&self.gpu.device, &self.gpu.queue), screen, size).unwrap()
    }

    /// Holds `MENU` until the panel takes it for held, drawing on as a host does.
    fn hold_menu(&mut self) {
        let at = [MENU[0] - SCREEN.x, MENU[1] - SCREEN.y];
        let at = self.panel.window_px_of(at);
        let began = std::time::Instant::now();
        let shown = (&self.flier.suite, &self.flier.world as _);
        assert!(self.panel.covers(at));
        self.panel.finger(1, TouchPhase::Down, at, shown);
        while began.elapsed() < std::time::Duration::from_millis(800) {
            assert_eq!(self.panel.held(shown), Vec::<CrewAction>::new());
            let gpu = (&self.gpu.device, &self.gpu.queue);
            self.panel.draw(gpu, shown);
        }
        self.panel.finger(1, TouchPhase::Up, at, shown);
        self.draw();
    }

    fn serve(&mut self, folder: &std::path::Path) {
        let gpu = (&self.gpu.device, &self.gpu.queue);
        serve_blocking(&mut self.panel, gpu, folder);
    }
}

#[test]
fn holding_the_menu_key_saves_the_screen_and_says_so() {
    let folder = tempfile::tempdir().unwrap();
    let pictures = folder.path().join("Screenshots");
    let mut cockpit = Cockpit::new();
    cockpit.serve(&pictures);
    assert!(!pictures.exists(), "nobody asked");

    cockpit.hold_menu();
    let before = cockpit.seen();
    cockpit.serve(&pictures);
    let saved = image::open(pictures.join("screenshot-0001.png")).unwrap();
    assert_eq!((saved.width(), saved.height()), {
        let (_, [width, height]) = cockpit.panel.screen();
        (width, height)
    });
    assert_eq!(saved.to_rgba8().into_raw(), before);
    // The display says so from its next frame on, and the next picture is another file.
    cockpit.draw();
    assert_ne!(cockpit.seen(), before);
    cockpit.hold_menu();
    cockpit.serve(&pictures);
    assert!(pictures.join("screenshot-0002.png").exists());
}

#[test]
fn nothing_is_saved_when_pictures_are_disabled_or_have_no_place() {
    let folder = tempfile::tempdir().unwrap();
    let mut cockpit = Cockpit::new();
    // A file stands where the folder should be: the crew is told nothing.
    let taken = folder.path().join("taken");
    std::fs::write(&taken, "").unwrap();
    cockpit.hold_menu();
    let before = cockpit.seen();
    cockpit.serve(&taken);
    cockpit.draw();
    assert_eq!(cockpit.seen(), before);

    // With a place for it the same key saves one, until pictures are disabled.
    let pictures = folder.path().join("Screenshots");
    cockpit.hold_menu();
    cockpit.serve(&pictures);
    let saved = || std::fs::read_dir(&pictures).unwrap().count();
    assert_eq!(saved(), 1);
    let mut display = cockpit.flier.suite.settings.display;
    display.screenshots = false;
    cockpit.flier.send(Command::Set(Setting::Display(display)));
    cockpit.hold_menu();
    cockpit.serve(&pictures);
    assert_eq!(saved(), 1);
}
