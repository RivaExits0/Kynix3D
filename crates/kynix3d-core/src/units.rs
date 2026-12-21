//! Unit handling: millimetres (default) and inches with automatic conversion.
//! Sculta parity: all internal geometry is stored in millimetres.

/// Unit of measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Unit {
    Mm,
    In,
}

impl Unit {
    /// Convert a value from `from` unit to `to` unit.
    pub fn convert(value: f64, from: Unit, to: Unit) -> f64 {
        if from == to {
            return value;
        }
        match (from, to) {
            (Unit::In, Unit::Mm) => value * 25.4,
            (Unit::Mm, Unit::In) => value / 25.4,
            _ => value,
        }
    }

    /// Convert a 3-vector from `from` unit to `to` unit.
    pub fn convert_vec3(v: crate::math::Vec3, from: Unit, to: Unit) -> crate::math::Vec3 {
        let f = match (from, to) {
            (Unit::In, Unit::Mm) => 25.4,
            (Unit::Mm, Unit::In) => 1.0 / 25.4,
            _ => 1.0,
        };
        crate::math::Vec3::new(v.x * f, v.y * f, v.z * f)
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Unit::Mm => "mm",
            Unit::In => "in",
        }
    }
}

impl Default for Unit {
    fn default() -> Self {
        Unit::Mm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_convert_in_to_mm() {
        assert!((Unit::convert(1.0, Unit::In, Unit::Mm) - 25.4).abs() < 1e-9);
    }

    #[test]
    fn unit_convert_mm_to_in() {
        assert!((Unit::convert(25.4, Unit::Mm, Unit::In) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn unit_convert_same() {
        assert!((Unit::convert(5.0, Unit::Mm, Unit::Mm) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn unit_convert_vec3() {
        let v = crate::math::Vec3::new(1.0, 2.0, 3.0);
        let mm = Unit::convert_vec3(v, Unit::In, Unit::Mm);
        assert!((mm.x - 25.4).abs() < 1e-9);
        assert!((mm.y - 50.8).abs() < 1e-9);
        assert!((mm.z - 76.2).abs() < 1e-9);
    }
}
