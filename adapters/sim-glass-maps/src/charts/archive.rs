//! Finding chart archives on the local disk.

use std::{
    fmt::Write as _,
    fs::File,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

use sim_glass::Chart;

use super::{ChartArchive, Charts};
use crate::ChartError;

/// Names of the archives in a directory of them.
const FILES: [(Chart, &str); 3] = [
    (Chart::Visual, "vfr_sectional.pmtiles"),
    (Chart::LowEnroute, "ifr_low.pmtiles"),
    (Chart::HighEnroute, "ifr_high.pmtiles"),
];
/// Bytes of the fixed header an archive starts with.
const HEADER_BYTES: usize = 127;
/// What every archive this engine reads starts with: the format's name and version.
const MAGIC: &[u8] = b"PMTiles\x03";
/// Kinds of tile the engine decodes pictures from: PNG, JPEG and WebP. An archive of mixed
/// pictures names one of them, and each tile's own first bytes tell.
const PICTURES: std::ops::RangeInclusive<u8> = 2..=4;

fn first(directories: &[PathBuf], name: &str) -> Option<PathBuf> {
    let mut paths = directories.iter().map(|directory| directory.join(name));
    paths.find(|path| path.is_file())
}

impl Charts {
    /// The charts whose archives lie in `directories`, the first the most trusted, and why
    /// any that is there is left out. The archives are `vfr_sectional.pmtiles`,
    /// `ifr_low.pmtiles` and `ifr_high.pmtiles`.
    ///
    /// Only the header of each archive is read.
    #[must_use]
    pub fn in_directories_blocking(directories: &[PathBuf]) -> (Self, Vec<ChartError>) {
        let mut charts = Self::default();
        let mut left_out = Vec::new();
        for (chart, name) in FILES {
            match first(directories, name).map(|path| ChartArchive::open_blocking(&path)) {
                Some(Ok(archive)) => charts = charts.with(chart, archive),
                Some(Err(error)) => left_out.push(error),
                None => {}
            }
        }
        (charts, left_out)
    }

    /// The names of the archives, the smallest first.
    #[must_use]
    pub fn file_names() -> Vec<String> {
        let mut names = FILES.map(|(_, name)| name.to_owned());
        names.reverse();
        names.to_vec()
    }

    /// The archives [`in_directories_blocking`](Self::in_directories_blocking) would open:
    /// gathered in one directory of another device, they make the same charts there.
    #[must_use]
    pub fn files(directories: &[PathBuf]) -> Vec<PathBuf> {
        let names = Self::file_names().into_iter();
        names.filter_map(|name| first(directories, &name)).collect()
    }
}

impl ChartArchive {
    /// The archive at `path`, of which the header is read and checked against the file's
    /// size: one cut off in the copying would otherwise show as holes in the chart.
    pub fn open_blocking(path: &Path) -> Result<Self, ChartError> {
        let failed = |source: std::io::Error| match source.kind() {
            ErrorKind::NotFound => ChartError::Missing {
                path: path.to_owned(),
            },
            _ => ChartError::Unreadable {
                path: path.to_owned(),
                source,
            },
        };
        let unsuitable = |detail| ChartError::Unsuitable {
            path: path.to_owned(),
            detail,
        };
        // The engine opens the file later, from wherever the process then is.
        let whole_path = std::path::absolute(path).map_err(failed)?;
        let file = File::open(&whole_path).map_err(failed)?;
        let size = file.metadata().map_err(failed)?.len();
        let mut bytes = Vec::with_capacity(HEADER_BYTES);
        file.take(HEADER_BYTES as u64)
            .read_to_end(&mut bytes)
            .map_err(failed)?;
        if !bytes.starts_with(MAGIC) {
            return Err(unsuitable("it is not a PMTiles archive of version 3"));
        }
        let header =
            Header::parse(&bytes).ok_or_else(|| unsuitable("it ends within its header"))?;
        if !PICTURES.contains(&header.kind) {
            return Err(unsuitable("its tiles are not pictures"));
        }
        if header.end > size {
            return Err(unsuitable("it is cut off"));
        }
        let name = whole_path
            .to_str()
            .ok_or_else(|| unsuitable("its path is not Unicode"))?;
        Ok(Self {
            tiles: format!("pmtiles://{}/{{z}}/{{x}}/{{y}}", file_url(name)),
            zooms: header.zooms,
            bounds_e7: header.bounds_e7,
        })
    }
}

/// What an archive says of itself.
struct Header {
    /// Where the last tile ends.
    end: u64,
    kind: u8,
    zooms: [u8; 2],
    bounds_e7: [i32; 4],
}

impl Header {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let [west, south, east, north] = [102, 106, 110, 114].map(|at| {
            bytes
                .get(at..)
                .and_then(<[u8]>::first_chunk)
                .copied()
                .map(i32::from_le_bytes)
        });
        let long = |at| {
            bytes
                .get(at..)
                .and_then(<[u8]>::first_chunk)
                .copied()
                .map(u64::from_le_bytes)
        };
        Some(Self {
            end: long(56)?.saturating_add(long(64)?),
            kind: *bytes.get(99)?,
            zooms: [*bytes.get(100)?, *bytes.get(101)?],
            bounds_e7: [west?, south?, east?, north?],
        })
    }
}

/// The address of the file at the absolute `path`. A brace or a blank would be taken for
/// part of the tile's address, so all but plain characters are written by their number.
fn file_url(path: &str) -> String {
    let mut url = String::from("file://");
    if !path.starts_with('/') {
        url.push('/');
    }
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            url.push(char::from(byte));
        } else {
            // Writing to a string cannot fail.
            write!(url, "%{byte:02X}").ok();
        }
    }
    url
}
