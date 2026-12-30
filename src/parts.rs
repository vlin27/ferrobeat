//! For the large effects whose settings sit in several parts: finds, changes and lists a setting by its whole
//! name, such as `amp.gain` or, where a part is there several times, `drive2.mix`.

use crate::sounds::Range;
use serde_json::{Map, Value};

/// Makes the type that holds the parts. The settings of `whole` have no name in front of theirs.
macro_rules! parts {
    ($(#[$m:meta])* $t:ident {
        whole: $w:ty;
        one { $($o:ident: $ot:ty, $odoc:literal;)* }
        many { $($a:ident: [$at:ty; $n:expr], $adoc:literal;)* }
    }) => {
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
        #[serde(default)]
        pub struct $t { pub whole: $w, $(pub $o: $ot,)* $(pub $a: [$at; $n],)* }
        impl $crate::parts::Parts for $t {
            fn knob(&mut self, name: &str) -> Option<(&mut f32, $crate::sounds::Range)> {
                match name.split_once('.') {
                    None => self.whole.knob(name),
                    $(Some((stringify!($o), k)) => self.$o.knob(k),)*
                    Some((head, _k)) => match $crate::moves::numbered(head)? {
                        $((stringify!($a), i) => self.$a.get_mut(i)?.knob(_k),)*
                        _ => None,
                    },
                }
            }
            fn put(&mut self, name: &str, v: &serde_json::Value) -> Option<Result<(), String>> {
                use $crate::moves::{numbered, put_field};
                match name.split_once('.') {
                    None => put_field(&mut self.whole, name, v),
                    $(Some((stringify!($o), k)) => put_field(&mut self.$o, k, v),)*
                    Some((head, _k)) => match numbered(head)? {
                        $((stringify!($a), i) => put_field(self.$a.get_mut(i)?, _k, v),)*
                        _ => None,
                    },
                }
            }
            fn tame(&mut self) {
                self.whole.tame();
                $(self.$o.tame();)*
                $(self.$a.iter_mut().for_each($crate::sounds::Settings::tame);)*
            }
            fn changed(&self) -> serde_json::Map<String, serde_json::Value> {
                use $crate::moves::put_changed;
                let base = Self::default();
                let mut m = $crate::sounds::changed(&self.whole, &base.whole).as_object().cloned().unwrap_or_default();
                $(put_changed(&mut m, stringify!($o), &self.$o, &base.$o);)*
                $(for i in 0..$n {
                    put_changed(&mut m, &format!("{}{}", stringify!($a), i + 1), &self.$a[i], &base.$a[i]);
                })*
                m
            }
            fn describe() -> serde_json::Map<String, serde_json::Value> {
                let mut m = <$w>::describe().as_object().cloned().unwrap_or_default();
                $(m.insert(stringify!($o).into(), serde_json::json!({
                    "about": format!("{}. Write {}.name of the setting", $odoc, stringify!($o)), "settings": <$ot>::describe()
                }));)*
                $(m.insert(concat!(stringify!($a), "1").into(), serde_json::json!({
                    "about": format!("{0}, number 1 of {2}. Write {1}1.name of the setting, up to {1}{2}", $adoc, stringify!($a), $n), "settings": <$at>::describe()
                }));)*
                m
            }
            fn owns(name: &str) -> bool {
                name.split_once('.').is_some_and(|(head, _)| {
                    [$(stringify!($o)),*].contains(&head)
                        || $crate::moves::numbered(head).is_some_and(|_at| false $(|| _at.0 == stringify!($a) && _at.1 < $n)*)
                })
            }
        }
    };
}
pub(crate) use parts;

pub trait Parts: Default + Copy {
    /// Runs on the audio thread, so it must not allocate.
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)>;
    /// Sets one that is not a plain number.
    fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>>;
    fn tame(&mut self);
    /// What differs from a new one, by name.
    fn changed(&self) -> Map<String, Value>;
    fn describe() -> Map<String, Value>;
    /// Whether the name is in one of the parts, which no other effect has.
    fn owns(name: &str) -> bool;
}

/// What an effect made of parts has besides them, such as drawings.
pub trait Extra {
    fn put_own(&mut self, _name: &str, _v: &Value) -> Option<Result<(), String>> {
        None
    }
    fn tame_own(&mut self) {}
    fn changed_own(&self, _m: &mut Map<String, Value>) {}
    fn describe_own(_m: &mut Map<String, Value>) {}
    fn owns_own(_name: &str) -> bool {
        false
    }
    /// What stays when a ready-made sound takes the place of `old`.
    fn keep_own(&mut self, _old: &Self) {}
    /// Every part that has a character.
    fn characters(&mut self) -> Vec<&mut crate::bass::Character>;
}

/// Makes a large effect out of `sound`, which has parts, and `motion`.
macro_rules! large {
    ($t:ident, $sound:ident, $character:literal) => {
        impl $crate::effects::Large for $t {
            const KIND: $crate::sounds::FxKind = $crate::sounds::FxKind::$t;
            fn of(e: &$crate::sounds::Effect) -> Option<&Self> {
                if let $crate::sounds::Effect::$t(x) = e { Some(x) } else { None }
            }
            fn whole(&self) -> $crate::sounds::Effect {
                $crate::sounds::Effect::$t(Box::new(self.clone()))
            }
            fn motion(&mut self) -> &mut Moves {
                &mut self.motion
            }
            fn keep(&mut self, old: &Self) {
                $crate::parts::Extra::keep_own(self, old);
            }
            fn character(&self) -> Option<Character> {
                let mut s = self.clone();
                let all = $crate::parts::Extra::characters(&mut s);
                let c = *all[0];
                all.iter().all(|x| **x == c).then_some(c)
            }
            fn set_character(&mut self, c: Character) {
                $crate::parts::Extra::characters(self).into_iter().for_each(|x| *x = c);
            }
            fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
                if name == "character" {
                    return Some(serde_json::from_value(v.clone()).map(|c| self.set_character(c)).map_err(|e| format!("'character' is not valid: {e}")));
                }
                let own = $crate::parts::Extra::put_own(self, name, v).or_else(|| self.sound.put(name, v));
                own.or_else(|| self.motion.put(name, v, linkable, |t| $crate::effects::pattern(t).cloned()))
            }
        }
        impl Settings for $t {
            fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
                if Moves::owns(name) { self.motion.knob(name) } else { self.sound.knob(name) }
            }
            fn tame(&mut self) {
                self.sound.tame();
                $crate::parts::Extra::tame_own(self);
                self.motion.tame(linkable);
            }
            /// Only names that belong to nothing else, because an insert's volume is also called level.
            fn has(name: &str) -> bool {
                $sound::owns(name) || <$t as $crate::parts::Extra>::owns_own(name)
            }
            fn differs(&self) -> Value {
                let mut m = self.sound.changed();
                $crate::parts::Extra::changed_own(self, &mut m);
                m.append(&mut self.motion.changed());
                $crate::sounds::short(Value::Object(m))
            }
            fn turn(&mut self, patch: &Map<String, Value>) -> Option<Result<(), String>> {
                Some($crate::effects::turn(self, patch))
            }
            fn describe() -> Value {
                let mut m = $sound::describe();
                m.insert("character".into(), serde_json::json!({"about": $character}));
                <$t as $crate::parts::Extra>::describe_own(&mut m);
                m.append(&mut Moves::describe());
                $crate::effects::describe_ready(&mut m, <$t as $crate::effects::Large>::KIND);
                Value::Object(m)
            }
        }
    };
}
pub(crate) use large;
