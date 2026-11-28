//! Read LED positions, as defined in SPEC.md (LED positions).

use std::path::Path;

use anyhow::{Context, Result, bail};

pub const MIN_LEDS: usize = 2;
pub const MAX_LEDS: usize = 500;

const COLUMNS: [&str; 5] = ["index", "x", "y", "z", "views"];

#[derive(Clone, Debug, PartialEq)]
pub struct Led {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// How many observations placed the LED; 0 means interpolated.
    pub views: u32,
}

/// Read `leds.csv`, failing with the line number of the first problem.
pub fn read_leds(path: &Path) -> Result<Vec<Led>> {
    let shown = path.display();
    let mut reader = csv::Reader::from_path(path).with_context(|| format!("can't read {shown}"))?;
    let headers = reader.headers().with_context(|| format!("can't read {shown}"))?.clone();
    let mut columns = [0; COLUMNS.len()];
    let mut missing = Vec::new();
    for (slot, name) in columns.iter_mut().zip(COLUMNS) {
        match headers.iter().position(|h| h == name) {
            Some(i) => *slot = i,
            None => missing.push(name),
        }
    }
    if !missing.is_empty() {
        bail!("{shown}: missing column {}", missing.join(", "));
    }

    let mut leds = Vec::new();
    for record in reader.records() {
        let record = record.with_context(|| format!("can't read {shown}"))?;
        let line = record.position().map_or(0, |p| p.line());
        let field = |i: usize| record.get(columns[i]).unwrap_or("").trim();
        let parsed = (|| {
            Some(Led {
                index: field(0).parse().ok()?,
                x: field(1).parse().ok()?,
                y: field(2).parse().ok()?,
                z: field(3).parse().ok()?,
                views: field(4).parse().ok()?,
            })
        })();
        let Some(led) = parsed else {
            bail!(
                "{shown}, line {line}: expected whole numbers for index and views, \
                 and numbers for x, y, and z"
            );
        };
        if ![led.x, led.y, led.z].iter().all(|v| v.is_finite()) {
            bail!("{shown}, line {line}: x, y, and z must be finite");
        }
        leds.push(led);
    }
    for (expected, led) in leds.iter().enumerate() {
        if led.index != expected {
            bail!("{shown}: expected LED {expected} next, found {}", led.index);
        }
    }
    if !(MIN_LEDS..=MAX_LEDS).contains(&leds.len()) {
        bail!("{shown}: {} LEDs is outside {MIN_LEDS} to {MAX_LEDS}", leds.len());
    }
    Ok(leds)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn read(text: &str) -> Result<Vec<Led>> {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(text.as_bytes()).unwrap();
        read_leds(file.path())
    }

    #[test]
    fn reads_columns_by_name_and_ignores_unknown_ones() {
        let leds = read("views,z,y,x,index,extra\n2,3.0,2.0,1.0,0,a\n0,-1,-2,-3,1,b\n").unwrap();
        assert_eq!(
            leds,
            vec![
                Led { index: 0, x: 1.0, y: 2.0, z: 3.0, views: 2 },
                Led { index: 1, x: -3.0, y: -2.0, z: -1.0, views: 0 },
            ]
        );
    }

    #[test]
    fn names_missing_columns() {
        let e = read("index,x,y\n0,0,0\n").unwrap_err().to_string();
        assert!(e.ends_with("missing column z, views"), "{e}");
    }

    #[test]
    fn names_the_line_of_a_bad_row() {
        let e = read("index,x,y,z,views\n0,0,0,0,1\n1,0,zero,0,1\n").unwrap_err().to_string();
        assert!(e.contains("line 3: expected whole numbers"), "{e}");
        let e = read("index,x,y,z,views\n0,0,0,0,-1\n1,0,0,0,1\n").unwrap_err().to_string();
        assert!(e.contains("line 2"), "{e}");
        let e = read("index,x,y,z,views\n0,0,inf,0,1\n1,0,0,0,1\n").unwrap_err().to_string();
        assert!(e.contains("line 2: x, y, and z must be finite"), "{e}");
    }

    #[test]
    fn requires_every_index_in_order() {
        let e = read("index,x,y,z,views\n0,0,0,0,1\n2,0,0,0,1\n").unwrap_err().to_string();
        assert!(e.ends_with("expected LED 1 next, found 2"), "{e}");
    }

    #[test]
    fn requires_a_supported_count() {
        let e = read("index,x,y,z,views\n0,0,0,0,1\n").unwrap_err().to_string();
        assert!(e.ends_with("1 LEDs is outside 2 to 500"), "{e}");
    }
}
