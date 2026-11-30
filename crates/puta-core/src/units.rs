//! Measurement units. All geometry in the model is stored in PostScript points.

pub const PT_PER_IN: f64 = 72.0;
pub const PT_PER_MM: f64 = 72.0 / 25.4;
pub const PT_PER_PICA: f64 = 12.0;
pub const PT_PER_CICERO: f64 = 12.7872;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Unit {
    Points,
    Picas,
    Inches,
    Millimeters,
    Ciceros,
}

impl Unit {
    pub fn to_points(self, v: f64) -> f64 {
        match self {
            Unit::Points => v,
            Unit::Picas => v * PT_PER_PICA,
            Unit::Inches => v * PT_PER_IN,
            Unit::Millimeters => v * PT_PER_MM,
            Unit::Ciceros => v * PT_PER_CICERO,
        }
    }
    pub fn from_points(self, pt: f64) -> f64 {
        match self {
            Unit::Points => pt,
            Unit::Picas => pt / PT_PER_PICA,
            Unit::Inches => pt / PT_PER_IN,
            Unit::Millimeters => pt / PT_PER_MM,
            Unit::Ciceros => pt / PT_PER_CICERO,
        }
    }
}
