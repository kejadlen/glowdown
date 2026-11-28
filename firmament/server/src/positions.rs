//! Read LED positions, as defined in SPEC.md (LED positions).

use camino::Utf8Path;

use crate::cone::Cone;
use crate::error::Error;
use crate::error::RowProblem;

pub const MIN_LEDS: usize = 2;
pub const MAX_LEDS: usize = 500;

const COLUMNS: [&str; 5] = ["index", "x", "y", "z", "views"];
// Not required: positions files from before them exist.
const SUSPECT: &str = "suspect";
const EXTRAPOLATED: &str = "extrapolated";
// The same on every row, and either all present or all absent.
const CONE_COLUMNS: [&str; 4] = ["cone_axis_x", "cone_axis_z", "cone_apex_y", "cone_slope"];

/// A positions file: its LEDs, by index, and the cone they were fitted to, if any.
#[derive(Clone, Debug, PartialEq)]
pub struct Positions {
    pub leds: Vec<Led>,
    pub cone: Option<Cone>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Led {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// How many observations placed the LED; 0 means interpolated.
    pub views: u32,
    /// The solver placed this LED, then dropped the placement as a bad reading.
    pub suspect: bool,
    /// Placed past the string's last placed LED, with no anchor on one side.
    pub extrapolated: bool,
}

/// Read `leds.csv`, failing with the line number of the first problem.
pub fn read(path: &Utf8Path) -> Result<Positions, Error> {
    let file = fs_err::File::open(path)?;
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(file);
    let csv_error = |source| Error::Csv { path: path.to_owned(), source };
    let headers = reader.headers().map_err(csv_error)?;
    let columns = Columns::find(headers)
        .map_err(|columns| Error::MissingColumns { path: path.to_owned(), columns })?;

    let mut leds = Vec::new();
    let mut cone = None;
    for record in reader.records() {
        let record = record.map_err(csv_error)?;
        let line = record.position().map_or(0, csv::Position::line);
        let bad_row = |problem| Error::BadRow { path: path.to_owned(), line, problem };
        leds.push(columns.led(&record).map_err(bad_row)?);
        if cone.is_none() {
            cone = columns.cone(&record).map_err(bad_row)?;
        }
    }

    if let Some((expected, led)) = leds.iter().enumerate().find(|(i, led)| led.index != *i) {
        return Err(Error::OutOfOrder { path: path.to_owned(), expected, found: led.index });
    }
    if !(MIN_LEDS..=MAX_LEDS).contains(&leds.len()) {
        return Err(Error::LedCount { path: path.to_owned(), count: leds.len() });
    }
    Ok(Positions { leds, cone })
}

/// Where each column is in the file's records.
struct Columns {
    index: usize,
    x: usize,
    y: usize,
    z: usize,
    views: usize,
    suspect: Option<usize>,
    extrapolated: Option<usize>,
    cone: Option<[usize; 4]>,
}

impl Columns {
    /// Find the columns by name, or name the ones that are missing.
    fn find(headers: &csv::StringRecord) -> Result<Self, Vec<&'static str>> {
        let position = |name: &str| headers.iter().position(|h| h == name);
        let missing = |names: &[&'static str]| -> Vec<&'static str> {
            names.iter().copied().filter(|name| position(name).is_none()).collect()
        };

        let [Some(index), Some(x), Some(y), Some(z), Some(views)] = COLUMNS.map(position) else {
            return Err(missing(&COLUMNS));
        };
        let cone = match CONE_COLUMNS.map(position) {
            [Some(axis_x), Some(axis_z), Some(apex_y), Some(slope)] => {
                Some([axis_x, axis_z, apex_y, slope])
            }
            [None, None, None, None] => None,
            _ => return Err(missing(&CONE_COLUMNS)),
        };
        Ok(Self {
            index,
            x,
            y,
            z,
            views,
            suspect: position(SUSPECT),
            extrapolated: position(EXTRAPOLATED),
            cone,
        })
    }

    fn led(&self, record: &csv::StringRecord) -> Result<Led, RowProblem> {
        let field = |i: usize| record.get(i).unwrap_or_default().trim();
        let number = |i: usize| field(i).parse::<f64>().map_err(|_| RowProblem::NotNumbers);

        let index = field(self.index).parse::<usize>().map_err(|_| RowProblem::NotNumbers)?;
        let views = field(self.views).parse::<i64>().map_err(|_| RowProblem::NotNumbers)?;
        let [x, y, z] = [number(self.x)?, number(self.y)?, number(self.z)?];
        if ![x, y, z].iter().all(|v| v.is_finite()) {
            return Err(RowProblem::NotFinite);
        }
        if views < 0 {
            return Err(RowProblem::NegativeViews);
        }
        let views = u32::try_from(views).map_err(|_| RowProblem::NotNumbers)?;
        Ok(Led {
            index,
            x,
            y,
            z,
            views,
            suspect: flag(record, self.suspect, SUSPECT)?,
            extrapolated: flag(record, self.extrapolated, EXTRAPOLATED)?,
        })
    }

    fn cone(&self, record: &csv::StringRecord) -> Result<Option<Cone>, RowProblem> {
        let Some(columns) = self.cone else {
            return Ok(None);
        };
        let number = |i: usize| {
            record
                .get(i)
                .unwrap_or_default()
                .trim()
                .parse::<f64>()
                .map_err(|_| RowProblem::ConeNotNumbers)
        };
        let [axis_x, axis_z, apex_y, slope] = columns.map(number);
        let cone = Cone { axis_x: axis_x?, axis_z: axis_z?, apex_y: apex_y?, slope: slope? };
        let finite =
            [cone.axis_x, cone.axis_z, cone.apex_y, cone.slope].iter().all(|v| v.is_finite());
        // Written as a negation so a NaN slope fails it too.
        if !(finite && cone.slope > 0.0) {
            return Err(RowProblem::ConeSlope);
        }
        Ok(Some(cone))
    }
}

/// A 0 or 1 column; a file without the column, or a row that ends before it, means 0.
fn flag(
    record: &csv::StringRecord,
    column: Option<usize>,
    name: &'static str,
) -> Result<bool, RowProblem> {
    match column.and_then(|i| record.get(i)) {
        None | Some("0") => Ok(false),
        Some("1") => Ok(true),
        Some(_) => Err(RowProblem::NotAFlag(name)),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    fn read_text(text: impl AsRef<[u8]>) -> Result<Positions, Error> {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(text.as_ref()).unwrap();
        let path = Utf8Path::from_path(file.path()).unwrap();
        read(path)
    }

    fn led(
        index: usize,
        [x, y, z]: [f64; 3],
        views: u32,
        suspect: bool,
        extrapolated: bool,
    ) -> Led {
        Led { index, x, y, z, views, suspect, extrapolated }
    }

    #[test]
    fn reads_each_led_in_order_with_its_flags() {
        let positions = read_text(
            "index,x,y,z,views,suspect,extrapolated\n0,0.1,0.2,0.3,2,0,0\n1,-1,0,1.5,0,1,0\n2,0,0,0,0,0,1\n",
        )
        .unwrap();
        assert_eq!(
            positions,
            Positions {
                leds: vec![
                    led(0, [0.1, 0.2, 0.3], 2, false, false),
                    led(1, [-1.0, 0.0, 1.5], 0, true, false),
                    led(2, [0.0, 0.0, 0.0], 0, false, true),
                ],
                cone: None,
            }
        );
    }

    #[test]
    fn finds_columns_by_name_and_ignores_extras() {
        let positions =
            read_text("views,z,y,x,index,extra\n2,3.0,2.0,1.0,0,a\n0,-1,-2,-3,1,b\n").unwrap();
        assert_eq!(
            positions.leds,
            [led(0, [1.0, 2.0, 3.0], 2, false, false), led(1, [-3.0, -2.0, -1.0], 0, false, false)]
        );
    }

    #[test]
    fn reads_a_file_from_before_the_flag_columns() {
        let positions = read_text("index,x,y,z,views,suspect\n0,0,0,0,1,1\n1,0,0,0,0\n").unwrap();
        let flags: Vec<_> = positions.leds.iter().map(|l| (l.suspect, l.extrapolated)).collect();
        assert_eq!(flags, [(true, false), (false, false)]);
    }

    #[test]
    fn reads_the_cone_from_the_file() {
        let positions = read_text(
            "index,x,y,z,views,cone_axis_x,cone_axis_z,cone_apex_y,cone_slope\n\
             0,0.1,0.2,0.3,2,-0.0371,-2.1470,1.1110,0.2003\n\
             1,-1,0,1.5,0,-0.0371,-2.1470,1.1110,0.2003\n",
        )
        .unwrap();
        assert_eq!(
            positions.cone,
            Some(Cone { axis_x: -0.0371, axis_z: -2.147, apex_y: 1.111, slope: 0.2003 })
        );
    }

    #[test]
    fn rejects_malformed_files() {
        let cases = [
            ("index,x,y,views\n0,1,2,0\n1,1,2,0\n", "missing column z"),
            ("", "missing column index, x, y, z, views"),
            ("index,x,y,z,views\n0,0,0,0,0\n2,0,0,0,0\n", "expected LED 1 next, found 2"),
            ("index,x,y,z,views\n0,0,0,0,0\n0,0,0,0,0\n", "expected LED 1 next, found 0"),
            ("index,x,y,z,views\n0,0,0,0,0\n1,a,0,0,0\n", "line 3: expected whole numbers"),
            ("index,x,y,z,views\n0,0,0,0,0\n1,0,0,0\n", "line 3: expected whole numbers"),
            (
                "index,x,y,z,views\n0,0,0,0,99999999999\n1,0,0,0,0\n",
                "line 2: expected whole numbers",
            ),
            ("index,x,y,z,views\n0,0,0,0,0\n1,0,nan,0,0\n", "line 3: x, y, and z must be finite"),
            ("index,x,y,z,views\n0,0,0,0,-1\n1,0,0,0,0\n", "line 2: views must be 0 or more"),
            (
                "index,x,y,z,views,suspect\n0,0,0,0,0,1\n1,0,0,0,0,2\n",
                "line 3: suspect must be 0 or 1",
            ),
            (
                "index,x,y,z,views,extrapolated\n0,0,0,0,0,1\n1,0,0,0,0,x\n",
                "line 3: extrapolated must be 0 or 1",
            ),
            ("index,x,y,z,views\n0,0,0,0,0\n", "1 LEDs is outside 2 to 500"),
            (
                "index,x,y,z,views,cone_axis_x,cone_axis_z\n0,0,0,0,1,0,0\n",
                "missing column cone_apex_y, cone_slope",
            ),
            (
                "index,x,y,z,views,cone_axis_x,cone_axis_z,cone_apex_y,cone_slope\n0,0,0,0,1,0,0,1,x\n",
                "line 2: expected numbers for cone_axis_x",
            ),
            (
                "index,x,y,z,views,cone_axis_x,cone_axis_z,cone_apex_y,cone_slope\n0,0,0,0,1,0,0,1,0\n",
                "line 2: the cone's slope must be positive",
            ),
            (
                "index,x,y,z,views,cone_axis_x,cone_axis_z,cone_apex_y,cone_slope\n0,0,0,0,1,0,0,1,nan\n",
                "line 2: the cone's slope must be positive",
            ),
            (
                "index,x,y,z,views,cone_axis_x,cone_axis_z,cone_apex_y,cone_slope\n0,0,0,0,1,inf,0,1,1\n",
                "line 2: the cone's slope must be positive",
            ),
        ];
        for (text, expected) in cases {
            let message = read_text(text).unwrap_err().to_string();
            assert!(message.contains(expected), "{text:?}: {message}");
        }
    }

    #[test]
    fn names_the_file_it_cant_open_or_parse() {
        let message = read(Utf8Path::new("no/such/leds.csv")).unwrap_err().to_string();
        assert!(message.contains("no/such/leds.csv"), "{message}");
        let error = read_text(b"index,x,y,z,views\n\xff,0,0,0,0\n").unwrap_err();
        assert!(matches!(error, Error::Csv { .. }), "{error}");
    }
}
