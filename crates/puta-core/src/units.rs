//! Measurement units. All geometry in the model is stored in PostScript points.
//!
//! [`Measurement`] parses and formats the notations PageMaker users type into
//! dialog boxes: `8p6` (8 picas 6 points), `p6`, `12pt`, `12mm`, `1.5cm`,
//! `0.5in` / `0.5i` / `0.5"`, `1c3` (1 cicero 3 Didot points).

use std::fmt;
use std::str::FromStr;

/// PostScript points per inch.
pub const PT_PER_IN: f64 = 72.0;
/// PostScript points per millimetre.
pub const PT_PER_MM: f64 = 72.0 / 25.4;
/// PostScript points per pica.
pub const PT_PER_PICA: f64 = 12.0;
/// PostScript points per cicero (12 Didot points, as used by PageMaker).
pub const PT_PER_CICERO: f64 = 12.7872;
/// PostScript points per Didot point (1/12 cicero).
pub const PT_PER_DIDOT: f64 = PT_PER_CICERO / 12.0;

/// A measurement unit selectable in preferences and dialogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Unit {
    /// PostScript points (1/72 inch).
    Points,
    /// Picas (12 points); displayed as `8p6`.
    Picas,
    /// Inches.
    Inches,
    /// Millimetres.
    Millimeters,
    /// Ciceros (12 Didot points); displayed as `1c3`.
    Ciceros,
}

impl Unit {
    /// Converts `v` in this unit to points.
    pub fn to_points(self, v: f64) -> f64 {
        match self {
            Unit::Points => v,
            Unit::Picas => v * PT_PER_PICA,
            Unit::Inches => v * PT_PER_IN,
            Unit::Millimeters => v * PT_PER_MM,
            Unit::Ciceros => v * PT_PER_CICERO,
        }
    }

    /// Converts `pt` points to this unit.
    pub fn from_points(self, pt: f64) -> f64 {
        match self {
            Unit::Points => pt,
            Unit::Picas => pt / PT_PER_PICA,
            Unit::Inches => pt / PT_PER_IN,
            Unit::Millimeters => pt / PT_PER_MM,
            Unit::Ciceros => pt / PT_PER_CICERO,
        }
    }

    /// Short suffix used when formatting plain decimal values.
    pub fn suffix(self) -> &'static str {
        match self {
            Unit::Points => "pt",
            Unit::Picas => "p",
            Unit::Inches => "in",
            Unit::Millimeters => "mm",
            Unit::Ciceros => "c",
        }
    }
}

/// Error returned when a measurement string cannot be parsed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid measurement {0:?}")]
pub struct ParseMeasurementError(pub String);

/// A length together with the unit it was entered or should be shown in.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Measurement {
    /// Length in points.
    pub points: f64,
    /// Unit used for display.
    pub unit: Unit,
}

impl Measurement {
    /// Creates a measurement from a value expressed in `unit`.
    pub fn new(value: f64, unit: Unit) -> Self {
        Self {
            points: unit.to_points(value),
            unit,
        }
    }

    /// Creates a measurement from points, displayed in `unit`.
    pub fn from_points(points: f64, unit: Unit) -> Self {
        Self { points, unit }
    }

    /// The value in the display unit.
    pub fn value(&self) -> f64 {
        self.unit.from_points(self.points)
    }

    /// Parses a measurement; a bare number is interpreted as points.
    pub fn parse(s: &str) -> Result<Self, ParseMeasurementError> {
        Self::parse_with_default(s, Unit::Points)
    }

    /// Parses a measurement; a bare number is interpreted in `default`.
    pub fn parse_with_default(s: &str, default: Unit) -> Result<Self, ParseMeasurementError> {
        let err = || ParseMeasurementError(s.to_string());
        let t = s.trim().to_ascii_lowercase();
        if t.is_empty() {
            return Err(err());
        }
        let (neg, body) = match t.strip_prefix('-') {
            Some(rest) => (true, rest.trim_start()),
            None => (false, t.as_str()),
        };
        let num = |x: &str| -> Result<f64, ParseMeasurementError> {
            let x = x.trim();
            if x.is_empty() {
                return Ok(0.0);
            }
            let v: f64 = x.parse().map_err(|_| err())?;
            if v.is_finite() && v >= 0.0 {
                Ok(v)
            } else {
                Err(err())
            }
        };
        // Compound notations: "8p6", "p6", "8p", "1c3".
        let compound = |sep: char, unit: Unit, sub_pt: f64| -> Option<Result<Self, _>> {
            let (major, minor) = body.split_once(sep)?;
            if major.trim().is_empty() && minor.trim().is_empty() {
                return Some(Err(err()));
            }
            Some(num(major).and_then(|a| {
                num(minor).map(|b| Self::from_points(unit.to_points(a) + b * sub_pt, unit))
            }))
        };
        let suffixes: [(&str, Unit, f64); 9] = [
            ("pt", Unit::Points, 1.0),
            ("mm", Unit::Millimeters, 1.0),
            ("cm", Unit::Millimeters, 10.0),
            ("in", Unit::Inches, 1.0),
            ("pc", Unit::Picas, 1.0),
            ("cc", Unit::Ciceros, 1.0),
            ("ci", Unit::Ciceros, 1.0),
            ("\"", Unit::Inches, 1.0),
            ("i", Unit::Inches, 1.0),
        ];
        let parsed = if let Some((unit, scale, rest)) = suffixes
            .iter()
            .find_map(|(suf, u, k)| body.strip_suffix(suf).map(|r| (*u, *k, r)))
        {
            if rest.trim().is_empty() {
                return Err(err());
            }
            Self::new(num(rest)? * scale, unit)
        } else if let Some(r) = compound('p', Unit::Picas, 1.0) {
            r?
        } else if let Some(r) = compound('c', Unit::Ciceros, PT_PER_DIDOT) {
            r?
        } else {
            Self::new(num(body)?, default)
        };
        Ok(if neg {
            Self::from_points(-parsed.points, parsed.unit)
        } else {
            parsed
        })
    }

    /// Formats in the display unit, e.g. `8p6`, `1c3`, `12mm`, `0.5in`, `12pt`.
    /// Decimal values are rounded to at most three places.
    pub fn format(&self) -> String {
        fn trim(v: f64) -> String {
            let s = format!("{:.3}", v);
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s == "-0" {
                "0".to_string()
            } else {
                s.to_string()
            }
        }
        let sign = if self.points < -1e-9 { "-" } else { "" };
        let pt = self.points.abs();
        match self.unit {
            Unit::Picas | Unit::Ciceros => {
                let (per, sub, sep) = if self.unit == Unit::Picas {
                    (PT_PER_PICA, 1.0, 'p')
                } else {
                    (PT_PER_CICERO, PT_PER_DIDOT, 'c')
                };
                let mut major = (pt / per).floor();
                let mut minor = ((pt - major * per) / sub * 1000.0).round() / 1000.0;
                if minor >= 12.0 - 1e-9 {
                    major += 1.0;
                    minor = 0.0;
                }
                format!("{sign}{}{sep}{}", trim(major), trim(minor))
            }
            u => format!("{sign}{}{}", trim(u.from_points(pt)), u.suffix()),
        }
    }
}

impl FromStr for Measurement {
    type Err = ParseMeasurementError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl fmt::Display for Measurement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(s: &str) -> f64 {
        Measurement::parse(s).unwrap().points
    }

    #[test]
    fn parses_notations() {
        assert_eq!(pt("8p6"), 102.0);
        assert_eq!(pt("p6"), 6.0);
        assert_eq!(pt("8p"), 96.0);
        assert_eq!(pt("12pt"), 12.0);
        assert_eq!(pt("12"), 12.0);
        assert_eq!(pt("0.5in"), 36.0);
        assert_eq!(pt("0.5i"), 36.0);
        assert_eq!(pt("1\""), 72.0);
        assert!((pt("12mm") - 34.015_748).abs() < 1e-5);
        assert!((pt("1.2cm") - 34.015_748).abs() < 1e-5);
        assert!((pt("1c3") - (PT_PER_CICERO + 3.0 * PT_PER_DIDOT)).abs() < 1e-9);
        assert_eq!(pt(" -8p6 "), -102.0);
        assert_eq!(
            Measurement::parse_with_default("3", Unit::Picas)
                .unwrap()
                .points,
            36.0
        );
        for bad in ["", "p", "abc", "12xx", "mm", "1p2p3", "nanpt"] {
            assert!(Measurement::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn formats_round_trip() {
        for s in ["8p6", "0p6", "12pt", "12mm", "0.5in", "1c3", "-2p3"] {
            assert_eq!(Measurement::parse(s).unwrap().format(), s);
        }
        assert_eq!(
            Measurement::from_points(11.9999, Unit::Picas).format(),
            "1p0"
        );
    }
}
