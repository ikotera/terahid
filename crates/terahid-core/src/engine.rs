use crate::config::{
    app_matches, app_overlap, app_pattern_valid, button_valid, checked_modifiers, compatible,
    valid_id,
};
use crate::{
    Action, Config, ConfigError, Context, Device, DeviceProfile, Event, KeyboardLayout, Modifiers,
    Origin, Phase, Trigger,
};
use crate::{Point, gestures::GestureIndex};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision<'a> {
    PassThrough,
    Apply(&'a Action),
}

/// 検証済みの索引。`evaluate` は参照・検索・比較だけを行う。
pub struct Engine<'a> {
    gestures: GestureIndex<'a>,
    rules: HashMap<(&'a Trigger, Phase), Vec<Entry<'a>>>,
    devices: &'a std::collections::BTreeMap<String, DeviceProfile>,
    layout: Option<KeyboardLayout>,
}

type Rank = (i16, u8, usize, bool, bool, bool);

struct Entry<'a> {
    id: &'a str,
    action: &'a Action,
    patterns: Option<&'a [String]>,
    device: Option<&'a DeviceProfile>,
    layout: Option<KeyboardLayout>,
    modifiers: Option<Modifiers>,
    rank: Rank,
}

impl Entry<'_> {
    fn matches(&self, context: Context<'_>) -> bool {
        self.patterns.is_none_or(|ps| {
            context
                .app
                .is_some_and(|a| ps.iter().any(|p| app_matches(p, a)))
        }) && self
            .device
            .is_none_or(|p| context.device.is_some_and(|d| p.matches(d)))
            && self.layout.is_none_or(|l| Some(l) == context.layout)
            && self.modifiers.is_none_or(|m| m == context.modifiers)
    }
    fn overlaps(&self, other: &Self) -> bool {
        (match (self.patterns, other.patterns) {
            (Some(a), Some(b)) => a.iter().any(|x| b.iter().any(|y| app_overlap(x, y))),
            _ => true,
        }) && (match (self.device, other.device) {
            (Some(a), Some(b)) => a.overlaps(b),
            _ => true,
        }) && compatible(self.layout, other.layout)
            && compatible(self.modifiers, other.modifiers)
    }
}

impl<'a> Engine<'a> {
    pub fn compile(config: &'a Config) -> Result<Self, ConfigError> {
        if config.schema != 1 {
            return Err(ConfigError::invalid("schema", "only schema 1 is supported"));
        }
        for (id, patterns) in &config.app_groups {
            if !valid_id(id)
                || patterns.is_empty()
                || !patterns.iter().all(|p| app_pattern_valid(p))
            {
                return Err(ConfigError::invalid(
                    format!("app_groups.{id}"),
                    "expected a named, non-empty list of app IDs or prefixes",
                ));
            }
        }
        config.scroll.validate()?;
        config.cursor.validate()?;
        config.safety.validate()?;
        validate_devices(config)?;
        validate_actions(config)?;
        let gestures = GestureIndex::compile(&config.gestures)?;
        let mut rules: HashMap<_, Vec<Entry<'_>>> = HashMap::new();
        for (id, rule) in &config.rules {
            let error = |reason| ConfigError::invalid(format!("rules.{id}"), reason);
            if !valid_id(id) {
                return Err(error("invalid rule ID"));
            }
            let action = config.actions.get(&rule.action).ok_or_else(|| {
                ConfigError::invalid(
                    format!("rules.{id}.action"),
                    format!("unknown action {:?}", rule.action),
                )
            })?;
            let (app_rank, prefix_length, patterns) = match (&rule.app, &rule.group) {
                (Some(_), Some(_)) => return Err(error("app and group cannot be combined")),
                (Some(app), None) => {
                    if !app_pattern_valid(app) {
                        return Err(error("invalid app ID or prefix"));
                    }
                    if let Some(prefix) = app.strip_suffix('*') {
                        (2, prefix.len(), Some(std::slice::from_ref(app)))
                    } else {
                        (3, 0, Some(std::slice::from_ref(app)))
                    }
                }
                (None, Some(group)) => (
                    1,
                    0,
                    Some(
                        config
                            .app_groups
                            .get(group)
                            .ok_or_else(|| {
                                ConfigError::invalid(
                                    format!("rules.{id}.group"),
                                    format!("unknown app group {group:?}"),
                                )
                            })?
                            .as_slice(),
                    ),
                ),
                (None, None) => (0, 0, None),
            };
            let device = rule
                .device
                .as_ref()
                .map(|d| {
                    config.devices.get(d).ok_or_else(|| {
                        ConfigError::invalid(
                            format!("rules.{id}.device"),
                            format!("unknown device {d:?}"),
                        )
                    })
                })
                .transpose()?;
            let modifiers = rule
                .modifiers
                .as_deref()
                .map(|ms| checked_modifiers(&format!("rules.{id}.modifiers"), ms))
                .transpose()?;
            let press_only = matches!(
                rule.trigger,
                Trigger::Hotkey { .. } | Trigger::Gesture { .. } | Trigger::Scroll { .. }
            );
            if press_only && rule.phase != Phase::Press {
                return Err(error("hotkey, gesture and scroll only support press"));
            }
            if matches!(rule.trigger, Trigger::Hotkey { .. }) && modifiers.is_none() {
                return Err(error("hotkey requires exact modifiers (use [] for none)"));
            }
            match &rule.trigger {
                Trigger::Button { button } if !button_valid(*button) => {
                    return Err(error("button must be in 1..=32"));
                }
                Trigger::Gesture { button, gesture }
                    if !button_valid(*button) || !valid_id(gesture) =>
                {
                    return Err(error("gesture requires a valid ID and button in 1..=32"));
                }
                Trigger::Gesture { gesture, .. }
                    if !config.gestures.shapes.contains_key(gesture) =>
                {
                    return Err(ConfigError::invalid(
                        format!("rules.{id}.trigger"),
                        format!("unknown gesture {gesture:?}"),
                    ));
                }
                _ => {}
            }
            if matches!(
                action,
                Action::RemapKey { .. } | Action::RemapButton { .. } | Action::HoldModifiers { .. }
            ) && (!matches!(rule.trigger, Trigger::Key { .. } | Trigger::Button { .. })
                || rule.phase != Phase::Press)
            {
                return Err(error("held outputs require a key or button press"));
            }
            if rule.enabled {
                let candidate = Entry {
                    id,
                    action,
                    patterns,
                    device,
                    layout: rule.layout,
                    modifiers,
                    rank: (
                        rule.priority,
                        app_rank,
                        prefix_length,
                        device.is_some(),
                        rule.layout.is_some(),
                        modifiers.is_some(),
                    ),
                };
                let bucket = rules.entry((&rule.trigger, rule.phase)).or_default();
                if let Some(previous) = bucket
                    .iter()
                    .find(|x| candidate.rank == x.rank && candidate.overlaps(x))
                {
                    return Err(ConfigError::invalid(
                        format!("rules.{id}"),
                        format!(
                            "conflicts with rules.{}: overlapping input at equal precedence",
                            previous.id
                        ),
                    ));
                }
                bucket.push(candidate);
            }
        }
        // 登録ホットキーとキー押下は同じ物理入力から発生しうる。
        for ((trigger, phase), candidates) in &rules {
            if let Trigger::Hotkey { key } = trigger
                && let Some(raw) = rules.get(&(&Trigger::Key { key: *key }, *phase))
            {
                for hotkey in candidates {
                    if let Some(other) = raw.iter().find(|x| x.overlaps(hotkey)) {
                        return Err(ConfigError::invalid(
                            format!("rules.{}", hotkey.id),
                            format!("hotkey competes with raw key rules.{}", other.id),
                        ));
                    }
                }
            }
        }
        for entries in rules.values_mut() {
            entries.sort_unstable_by_key(|entry| std::cmp::Reverse(entry.rank));
        }
        Ok(Self {
            gestures,
            rules,
            devices: &config.devices,
            layout: config.default_layout,
        })
    }

    pub fn recognize_gesture(&self, points: &[Point]) -> Option<&'a str> {
        self.gestures.recognize(points)
    }

    pub fn device_profile(&self, device: Device<'_>) -> Option<&'a DeviceProfile> {
        self.devices
            .values()
            .find(|profile| profile.matches(device))
    }

    pub fn evaluate(&self, event: &Event<'_>) -> Decision<'a> {
        if event.origin == Origin::Emitted {
            return Decision::PassThrough;
        }
        let Some(entries) = self.rules.get(&(event.trigger, event.phase)) else {
            return Decision::PassThrough;
        };
        if event
            .context
            .device
            .and_then(|d| self.device_profile(d))
            .is_some_and(|p| p.ignore)
        {
            return Decision::PassThrough;
        }
        let context = Context {
            layout: event.context.layout.or(self.layout),
            ..event.context
        };
        match entries
            .iter()
            .find(|x| x.matches(context))
            .map(|x| x.action)
        {
            None | Some(Action::PassThrough) => Decision::PassThrough,
            Some(action) => Decision::Apply(action),
        }
    }
}

fn validate_devices(config: &Config) -> Result<(), ConfigError> {
    for (index, (id, profile)) in config.devices.iter().enumerate() {
        let field = format!("devices.{id}");
        if !valid_id(id)
            || profile.name.as_deref().is_some_and(|v| v.trim().is_empty())
            || profile
                .serial
                .as_deref()
                .is_some_and(|v| v.trim().is_empty())
        {
            return Err(ConfigError::invalid(
                field,
                "invalid device ID, name or serial",
            ));
        }
        for (key, multiplier) in [
            ("pointer_multiplier", profile.pointer_multiplier),
            ("wheel_multiplier", profile.wheel_multiplier),
        ] {
            if !multiplier.is_finite() || !(0.01..=100.0).contains(&multiplier) {
                return Err(ConfigError::invalid(
                    format!("{field}.{key}"),
                    "expected a finite multiplier in 0.01..=100",
                ));
            }
        }
        if let Some((other, _)) = config
            .devices
            .iter()
            .take(index)
            .find(|(_, p)| p.overlaps(profile))
        {
            return Err(ConfigError::invalid(
                field,
                format!("overlaps devices.{other}"),
            ));
        }
    }
    Ok(())
}

fn validate_actions(config: &Config) -> Result<(), ConfigError> {
    for (id, action) in &config.actions {
        let field = format!("actions.{id}");
        if !valid_id(id) {
            return Err(ConfigError::invalid(field, "invalid action ID"));
        }
        match action {
            Action::HoldModifiers { modifiers } if modifiers.is_empty() => {
                return Err(ConfigError::invalid(
                    field,
                    "expected at least one modifier",
                ));
            }
            Action::HoldModifiers { modifiers } | Action::SendKey { modifiers, .. } => {
                checked_modifiers(&field, modifiers)?;
            }
            Action::RemapButton { button } if !button_valid(*button) => {
                return Err(ConfigError::invalid(field, "button must be in 1..=32"));
            }
            _ => {}
        }
    }
    Ok(())
}
