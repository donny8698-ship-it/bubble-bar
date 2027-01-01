//! What the settings page can change. Anything missing or out of range in the file becomes the default.
use serde_json::{Map, Value, json};

/// One of a few options.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Choice { Theme, Tint, Rings, Place, Feel }
/// Anywhere between two ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level { Strength, Round, Gap, Icon, /** How much an icon grows when pointed at, in percent. */ Growth }
/// On or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Switch { Search, Tasks, Pc, Tide, Weather, Date, Bell, Grow, Keys, Files, Notes }

/// Name in the file, the options, the usual one.
const CHOICES: [(&str, &[&str], u8); 5] = [
    ("theme", &["Automatic", "Dark", "Light"], 0),
    ("tint", &["Clear", "Ocean", "Lagoon", "Violet", "Rose", "Ember", "Moss", "Windows accent"], 0),
    ("rings", &["Classic", "Sunset", "Sea", "Plain"], 0),
    ("place", &["Left", "Centre", "Right"], 1),
    ("feel", &["Calm", "Water", "Jelly"], 1),
];
/// Name in the file, lowest, highest, usual.
const LEVELS: [(&str, f32, f32, f32); 5] = [("strength", 0.0, 1.0, 0.5), ("round", 6.0, 20.0, 20.0), ("gap", 2.0, 24.0, 10.0), ("icon", 20.0, 32.0, 28.0), ("growth", 0.0, 120.0, 70.0)];
const SWITCHES: [&str; 11] = ["search", "task_view", "pc", "tide", "weather", "date", "bell", "grow", "windows_key", "file_explorer", "notifications"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs { choices: [u8; 5], levels: [f32; 5], on: [bool; 11] }
impl Default for Prefs {
    fn default() -> Self { Self { choices: CHOICES.map(|c| c.2), levels: LEVELS.map(|l| l.3), on: [true; 11] } }
}

impl Prefs {
    pub fn load(v: Option<&Value>) -> Self {
        let mut p = Self::default();
        let Some(v) = v else { return p };
        for (i, c) in CHOICES.iter().enumerate() {
            if let Some(n) = v.get(c.0).and_then(Value::as_str).and_then(|s| c.1.iter().position(|o| *o == s)) { p.choices[i] = n as u8 }
        }
        for (i, l) in LEVELS.iter().enumerate() {
            if let Some(n) = v.get(l.0).and_then(Value::as_f64) { p.levels[i] = (n as f32).clamp(l.1, l.2) }
        }
        for (i, s) in SWITCHES.iter().enumerate() { if let Some(b) = v.get(*s).and_then(Value::as_bool) { p.on[i] = b } }
        p
    }
    pub fn save(&self) -> Value {
        let mut m = Map::new();
        for (c, n) in CHOICES.iter().zip(self.choices) { m.insert(c.0.into(), json!(c.1[n as usize])); }
        for (l, n) in LEVELS.iter().zip(self.levels) { m.insert(l.0.into(), json!((n * 100.0).round() / 100.0)); }
        for (s, b) in SWITCHES.iter().zip(self.on) { m.insert((*s).into(), json!(b)); }
        Value::Object(m)
    }

    pub fn options(c: Choice) -> &'static [&'static str] { CHOICES[c as usize].1 }
    pub fn choice(&self, c: Choice) -> usize { self.choices[c as usize] as usize }
    pub fn choose(mut self, c: Choice, n: usize) -> Self { self.choices[c as usize] = n.min(Self::options(c).len() - 1) as u8; self }

    pub fn level(&self, l: Level) -> f32 { self.levels[l as usize] }
    /// Where the level is between its two ends, 0 to 1.
    pub fn share(&self, l: Level) -> f32 { let (_, a, b, _) = LEVELS[l as usize]; (self.level(l) - a) / (b - a) }
    pub fn set_share(mut self, l: Level, k: f32) -> Self {
        let (_, a, b, usual) = LEVELS[l as usize];
        let k = if k.is_finite() { k.clamp(0.0, 1.0) } else { 0.0 };
        let n = a + (b - a) * k;
        // sizes are whole; the usual place holds on a little, so it is easy to find again
        let s = Self::step(l) * (b - a);
        let n = if b - a > 1.0 { a + ((n - a) / s).round() * s } else { n };
        self.levels[l as usize] = if (n - usual).abs() < (b - a) * 0.02 { usual } else { n };
        self
    }
    /// The smallest step that changes something.
    pub fn step(l: Level) -> f32 { let (_, a, b, _) = LEVELS[l as usize]; if b - a > 50.0 { 5.0 / (b - a) } else if b - a > 1.0 { 1.0 / (b - a) } else { 0.05 } }

    pub fn on(&self, s: Switch) -> bool { self.on[s as usize] }
    pub fn flip(mut self, s: Switch) -> Self { self.on[s as usize] ^= true; self }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn survives_a_round_trip() {
        let p = Prefs::default().choose(Choice::Tint, 3).choose(Choice::Place, 0).set_share(Level::Gap, 0.25).set_share(Level::Strength, 0.8).flip(Switch::Weather).flip(Switch::Keys);
        assert_eq!(Prefs::load(Some(&serde_json::from_str(&p.save().to_string()).unwrap())), p);
        assert_ne!(p, Prefs::default());
        assert_eq!(p.flip(Switch::Weather).flip(Switch::Weather), p);
    }
    #[test]
    fn nonsense_becomes_the_default() {
        assert_eq!(Prefs::load(None), Prefs::default());
        for t in ["null", "[]", "7", "\"x\"", "{}", r#"{"theme":"Purple","tint":9,"round":"big","gap":null,"search":"yes","feel":["Jelly"]}"#] {
            assert_eq!(Prefs::load(Some(&serde_json::from_str(t).unwrap())), Prefs::default(), "{t}");
        }
        let p = Prefs::load(Some(&json!({"round": -400, "gap": 1e30, "icon": 25.0, "bell": false})));
        assert_eq!((p.level(Level::Round), p.level(Level::Gap), p.level(Level::Icon), p.on(Switch::Bell)), (6.0, 24.0, 25.0, false));
    }
    #[test]
    fn levels_stay_inside_and_every_step_counts() {
        for l in [Level::Strength, Level::Round, Level::Gap, Level::Icon, Level::Growth] {
            for k in [f32::NAN, f32::INFINITY, -3.0, 0.0, 0.5, 1.0, 9.0] { assert!((0.0..=1.0).contains(&Prefs::default().set_share(l, k).share(l))) }
            let mut p = Prefs::default().set_share(l, 0.0);
            while p.share(l) < 1.0 { let q = p.set_share(l, p.share(l) + Prefs::step(l)); assert!(q.share(l) > p.share(l), "{l:?} stuck at {}", p.share(l)); p = q }
        }
        assert_eq!(Prefs::default().choose(Choice::Theme, 99).choice(Choice::Theme), 2);
    }
}
